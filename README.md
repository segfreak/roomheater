# roomheater

**roomheater** is a lightweight, configurable, temperature-aware CPU stress testing utility for Linux.

It generates sustained CPU workloads using multiple worker threads and configurable workload modes, including integer arithmetic, floating-point operations, and optional SHA3 hashing. CPU temperatures are monitored continuously, with automatic workload termination when a configurable temperature threshold is reached.

The utility is designed to provide controlled, reproducible CPU stress testing with built-in thermal protection and minimal system dependencies.

## TODO

- [ ] **Improve temperature sensor detection** — filter hwmon sensors by device type and sensor name instead of considering every available `temp*_input` file. Prioritize CPU-specific sensors such as `coretemp` and `k10temp` to avoid including unrelated hardware temperatures in thermal protection decisions.
- [ ] **Improve temperature source identification** — distinguish CPU package, individual core, and other hardware temperature readings.
- [ ] **Add configurable sensor selection** — allow users to explicitly specify which temperature sensor should be used for thermal monitoring.

### Features

- **Multi-threaded workloads** — runs independent worker threads across available logical CPUs.
- **Multiple workload modes** — supports integer, floating-point, mixed, and optional SHA3 workloads.
- **Temperature monitoring** — reads temperature sensors directly from Linux hwmon and thermal sysfs interfaces.
- **Thermal protection** — automatically stops all workers when the configured temperature limit is reached.
- **Sensor failure protection** — terminates the test if temperature monitoring becomes unavailable.
- **Configurable duration** — supports timed and unlimited execution.
- **Configurable worker count** — allows controlling the number of concurrent worker threads.
- **Signal handling** — supports graceful termination through `SIGINT` and `SIGTERM`.
- **Minimal dependencies** — uses Linux kernel interfaces without requiring external hardware monitoring services.

### Requirements

- Linux operating system.
- Rust toolchain and Cargo.
- CPU temperature sensors exposed through sysfs.
- Read access to `/sys/class/hwmon` or `/sys/class/thermal`.

### Installation

Build the release binary:

```sh
cargo build --release
```

The executable will be available at:

```text
target/release/roomheater
```

### Usage

Run the stress test with default settings:

```sh
./roomheater
```

By default, the utility:
- Uses all available logical CPUs.
- Runs in mixed workload mode.
- Runs for 600 seconds.
- Uses a temperature limit of 85 °C.

### Command-Line Options

| Option | Description | Default |
|---|---|---|
| `-t, --threads` | Number of worker threads. | Logical CPU count |
| `-m, --mode` | Selects the workload mode. | `mixed` |
| `-d, --duration` | Test duration in seconds. | `600` |
| `--max-temp` | Maximum allowed CPU temperature in °C. | `85.0` |
| `--unsafe-no-temp` | Allows execution without a readable temperature sensor. | Disabled |
| `-h, --help` | Displays command-line help. | — |
| `-V, --version` | Displays version information. | — |

### Workload Modes

The utility provides several workload modes.

| Mode | Description |
|---|---|
| `integer` | Integer arithmetic and bitwise operations. |
| `float` | Floating-point arithmetic, fused multiply-add, square root, and reciprocal operations. |
| `mixed` | Combines integer and floating-point workloads. |
| `sha3` | Repeated SHA3-512 hashing. Requires the `sha3` feature. |

The mixed workload provides a combination of integer and floating-point operations. When compiled with the `sha3` feature, it also includes cryptographic hashing.

### Building with SHA3 Support

SHA3 support is optional and disabled by default.

Build with the feature enabled:

```sh
cargo build --release --features sha3
```

The `sha3` workload becomes available:

```sh
./roomheater --mode sha3
```

The mixed workload also includes SHA3 operations when this feature is enabled.

### Examples

**Run a mixed workload using all logical CPUs:**

```sh
./roomheater
```

**Run an integer workload:**

```sh
./roomheater --mode integer
```

**Run a floating-point workload using four threads:**

```sh
./roomheater --threads 4 --mode float
```

**Run a mixed workload for five minutes:**

```sh
./roomheater --duration 300 --mode mixed
```

**Run until interrupted or the temperature limit is reached:**

```sh
./roomheater --duration 0
```

**Set a custom temperature limit:**

```sh
./roomheater --max-temp 80
```

**Run without temperature monitoring:**

```sh
./roomheater --unsafe-no-temp
```

**Run SHA3-512 workload:**

```sh
./roomheater --features sha3 --mode sha3
```

Note: Cargo features must be specified when building or running through Cargo, not passed as arguments to the compiled executable. For a prebuilt executable, simply use `--mode sha3`.

### Temperature Monitoring

The utility reads temperature measurements directly from Linux sysfs interfaces.

The following locations are inspected:

| Interface | Description |
|---|---|
| `/sys/class/hwmon/` | Hardware monitoring sensors. |
| `/sys/class/thermal/` | Thermal subsystem temperature zones. |

All readable files matching `temp*_input` under hwmon devices are considered. Thermal zones are inspected through their corresponding `temp` files.

Temperature values are expected in millidegrees Celsius and converted into degrees Celsius.

The utility uses the highest valid temperature reading as the system temperature for thermal protection.

Temperature monitoring runs in a dedicated thread with a polling interval of one second.

### Thermal Protection

Thermal protection is enabled by default.

The default maximum temperature is 85 °C and can be changed through `--max-temp`.

When the highest detected temperature reaches or exceeds the configured limit:
1. The monitor detects the temperature threshold violation.
2. The shared stop flag is activated.
3. All worker threads stop processing their workloads.
4. The utility waits for worker termination.
5. The process exits.

If a previously available temperature sensor becomes unavailable, the utility also terminates the stress test for safety.

### Sensor Availability

Before starting the workload, the utility attempts to read at least one valid temperature measurement.

If no readable temperature sensor is found, execution is refused by default.

The `--unsafe-no-temp` option overrides this restriction:

```sh
./roomheater --unsafe-no-temp
```

**Warning:** Running without temperature monitoring disables temperature-based protection. The utility cannot automatically detect overheating in this mode.

### Runtime Output

During execution, the utility periodically reports the highest detected temperature.

Example:

```text
Initial maximum temperature: 42.0 °C
Starting 8 worker(s), mode: Mixed, limit: 85.0 °C
Duration: 600 seconds
[1s] temperature: 48.0 °C
[2s] temperature: 53.0 °C
[3s] temperature: 57.0 °C
[4s] temperature: 61.0 °C
```

When the configured temperature limit is reached, the test is stopped automatically.

Example:

```text
temperature limit reached (85.2 °C >= 85.0 °C); stopping workers
Stopped after 42.3 seconds.
```

### Shutdown Behavior

The utility supports graceful termination through `SIGINT` and `SIGTERM`.

Press `Ctrl+C` to stop the test manually:

```text
^C
Stopped after 35.6 seconds.
```

Worker threads periodically check the shared atomic stop flag and terminate their workloads when requested.

### Limitations

- Designed for Linux systems only.
- Requires readable temperature sensors unless `--unsafe-no-temp` is specified.
- Does not control CPU frequency or voltage.
- Does not directly control cooling fans.
- Does not guarantee that every reported temperature corresponds to the CPU package temperature.
- Uses the highest valid temperature reported by the inspected sensors, which may include non-CPU thermal zones.
- Does not provide per-core workload configuration.
- Does not provide benchmark scores or performance measurements.
- Does not guarantee protection against overheating when thermal monitoring is unavailable or inaccurate.

### Safety Notice

`roomheater` intentionally generates sustained CPU workloads and can cause high operating temperatures and power consumption.

Use an appropriate temperature limit for your hardware and cooling system. Monitor system stability and avoid running the utility on systems with inadequate cooling.

The default 85 °C threshold is a configurable safety limit, not a universal maximum operating temperature for all processors.