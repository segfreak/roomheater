use clap::{Parser, ValueEnum};
use rand::{Rng, rng};
use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Mode {
    Integer,
    Float,
    Mixed,
    #[cfg(feature = "sha3")]
    Sha3,
}

#[derive(Debug, Parser)]
#[command(version, about = "A temperature-aware CPU stress tester for Linux")]
struct Args {
    /// Number of worker threads (defaults to the number of logical CPUs).
    #[arg(short = 't', long)]
    threads: Option<usize>,

    /// Workload: integer, float, or mixed.
    #[arg(short, long, value_enum, default_value_t = Mode::Mixed)]
    mode: Mode,

    /// Run time in seconds; 0 means run until interrupted or the temperature limit is reached.
    #[arg(short = 'd', long, default_value_t = 600)]
    duration: u64,

    /// Stop when the highest detected temperature reaches this value, in Celsius.
    #[arg(long, default_value_t = 85.0)]
    max_temp: f64,

    /// Permit running when no readable temperature sensor is found. Not recommended.
    #[arg(long, default_value_t = false)]
    unsafe_no_temp: bool,
}

fn main() {
    if !cfg!(target_os = "linux") {
        eprintln!("roomheater currently supports Linux only.");
        std::process::exit(2);
    }

    let args = Args::parse();
    if !args.max_temp.is_finite() || !(30.0..=110.0).contains(&args.max_temp) {
        eprintln!("error: --max-temp must be between 30 and 110 °C");
        std::process::exit(2);
    }

    let threads = args.threads.unwrap_or_else(|| {
        thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1)
    });
    if threads == 0 || threads > 4096 {
        eprintln!("error: --threads must be between 1 and 4096");
        std::process::exit(2);
    }

    let initial_temp = read_max_temperature();
    if initial_temp.is_none() && !args.unsafe_no_temp {
        eprintln!(
            "error: no readable temperature sensor found under /sys/class/hwmon or /sys/class/thermal"
        );
        eprintln!(
            "       refusing to start without thermal monitoring; use --unsafe-no-temp to override"
        );
        std::process::exit(1);
    }
    if let Some(temp) = initial_temp {
        println!("Initial maximum temperature: {temp:.1} °C");
        if temp >= args.max_temp {
            eprintln!("error: current temperature is already at or above the configured limit");
            std::process::exit(1);
        }
    } else {
        eprintln!(
            "WARNING: thermal monitoring unavailable; this run has no temperature-based protection"
        );
    }

    let stop = Arc::new(AtomicBool::new(false));
    let signal_stop = Arc::clone(&stop);
    if let Err(err) = ctrlc::set_handler(move || {
        signal_stop.store(true, Ordering::Relaxed);
    }) {
        eprintln!("error: could not install signal handler: {err}");
        std::process::exit(1);
    }

    let started = Instant::now();
    let deadline = (args.duration != 0).then(|| started + Duration::from_secs(args.duration));
    let monitor_stop = Arc::clone(&stop);
    let max_temp = args.max_temp;
    let monitor = thread::spawn(move || {
        while !monitor_stop.load(Ordering::Relaxed) {
            match read_max_temperature() {
                Some(temp) => {
                    println!(
                        "[{:.0}s] temperature: {:.1} °C",
                        started.elapsed().as_secs_f64(),
                        temp
                    );
                    if temp >= max_temp {
                        eprintln!(
                            "temperature limit reached ({temp:.1} °C >= {max_temp:.1} °C); stopping workers"
                        );
                        monitor_stop.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                None => {
                    eprintln!(
                        "warning: temperature sensor became unavailable; stopping for safety"
                    );
                    monitor_stop.store(true, Ordering::Relaxed);
                    break;
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });

    println!(
        "Starting {threads} worker(s), mode: {:?}, limit: {:.1} °C",
        args.mode, args.max_temp
    );
    if args.duration == 0 {
        println!("Duration: unlimited (Ctrl+C to stop)");
    } else {
        println!("Duration: {} seconds", args.duration);
    }

    let mut workers = Vec::with_capacity(threads);
    for _ in 0..threads {
        let worker_stop = Arc::clone(&stop);
        let mode = args.mode;
        workers.push(thread::spawn(move || run_worker(worker_stop, mode)));
    }

    while !stop.load(Ordering::Relaxed) {
        if deadline.is_some_and(|end| Instant::now() >= end) {
            stop.store(true, Ordering::Relaxed);
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }

    for worker in workers {
        let _ = worker.join();
    }
    stop.store(true, Ordering::Relaxed);
    let _ = monitor.join();
    println!(
        "Stopped after {:.1} seconds.",
        started.elapsed().as_secs_f64()
    );
}

fn generate_random_bytes(len: usize) -> Vec<u8> {
    let mut buffer = vec![0u8; len];
    rng().fill_bytes(&mut buffer);
    buffer
}

fn run_worker(stop: Arc<AtomicBool>, mode: Mode) {
    let mut integer_state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut float_state = 1.000_001_f64;

    #[cfg(feature = "sha3")]
    let mut sha3_state = generate_random_bytes(4096);

    const BATCH_SIZE: usize = 64;

    while !stop.load(Ordering::Relaxed) {
        for _ in 0..BATCH_SIZE {
            if stop.load(Ordering::Relaxed) {
                break;
            }

            match mode {
                Mode::Integer => integer_work(&mut integer_state),
                Mode::Float => float_work(&mut float_state),

                #[cfg(feature = "sha3")]
                Mode::Sha3 => sha3_work(&mut sha3_state),

                Mode::Mixed => {
                    integer_work(&mut integer_state);
                    float_work(&mut float_state);

                    #[cfg(feature = "sha3")]
                    sha3_work(&mut sha3_state);
                }
            }
        }

        black_box((
            &integer_state,
            &float_state,
            #[cfg(feature = "sha3")]
            &sha3_state,
        ));
    }
}

#[inline]
#[cfg(feature = "sha3")]
fn sha3_work(state: &mut [u8]) {
    use sha3::{Digest, Sha3_512};

    let mut hasher = Sha3_512::new();

    hasher.update(&state);

    let digest = hasher.finalize();

    state[..64].copy_from_slice(&digest);
    black_box(state);
}

#[inline(always)]
fn integer_work(state: &mut u64) {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x = x
        .wrapping_mul(0xd6e8_feb8_6659_fd93)
        .wrapping_add(0xa076_1d64_78bd_642f);
    *state = x;
    black_box(x);
}

#[inline(always)]
fn float_work(state: &mut f64) {
    let mut x = *state;
    for _ in 0..8 {
        x = x.mul_add(1.000_000_119_209_289_6, 0.000_000_953_674_316_4);
        x = (x + 0.000_001).sqrt().recip();
        x = x.mul_add(x, 0.000_000_1);
    }
    if !x.is_finite() || x == 0.0 {
        x = 1.000_001;
    }
    *state = black_box(x);
}

fn read_max_temperature() -> Option<f64> {
    let mut readings = Vec::new();
    read_hwmon(&PathBuf::from("/sys/class/hwmon"), &mut readings);
    read_thermal_zones(&PathBuf::from("/sys/class/thermal"), &mut readings);
    readings.into_iter().reduce(f64::max)
}

fn read_hwmon(root: &Path, readings: &mut Vec<f64>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(files) = fs::read_dir(&dir) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("temp") && name.ends_with("_input") {
                if let Some(temp) = read_millidegrees(&file.path()) {
                    readings.push(temp);
                }
            }
        }
    }
}

fn read_thermal_zones(root: &Path, readings: &mut Vec<f64>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("thermal_zone")
        {
            if let Some(temp) = read_millidegrees(&path.join("temp")) {
                readings.push(temp);
            }
        }
    }
}

fn read_millidegrees(path: &Path) -> Option<f64> {
    let raw = fs::read_to_string(path).ok()?;
    let milli: i64 = raw.trim().parse().ok()?;
    let celsius = milli as f64 / 1000.0;
    (celsius.is_finite() && (-20.0..=150.0).contains(&celsius)).then_some(celsius)
}
