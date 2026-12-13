# cron-parser-rs

Fast, O(1)-bounded, 2026-CVE-hardened Rust drop-in replacement for `cron-parser` backed by `chrono-tz` bitmask scheduling and NAPI-RS.

## Features

- **Drop-in `cron-parser` v5 API** (`CronExpressionParser.parse`, `CronExpression`, `CronDate`, `CronFileParser.parse` / `parseFileSync` / `parseFile`, plus legacy v4 `parseExpression` and `iterate` aliases)
- **Single-crossing batch API**: `take(limit)`, `nextN(count)`, `prevN(count)`, and `takeTimestamps(limit)` compute hundreds/thousands of occurrences in one native call
- **Full cron syntax**: 5- and 6-field (seconds), `@yearly`/`@annually`/`@monthly`/`@weekly`/`@daily`/`@midnight`/`@hourly`/`@minutely`/`@secondly`/`@weekdays`/`@weekends`, `L`, `LW`, `15W`, `5L`, `5#3`, `?`, Jenkins `H` / `H(a-b)/step` with deterministic `hashSeed`
- **Full IANA timezones & DST**: backed by compiled-in `chrono-tz` with spring-forward and fall-back handling matching `cron-parser` v5
- **Memory-safe Rust core**: `#![forbid(unsafe_code)]` on every core module, zero runtime npm dependencies
- **2026 CVE-hardened**:
  - `CVE-2026-137058`: unbounded `H/<step>` heap exhaustion -> strict `u32` step bounded to `1..=field_span`
  - Nov 16 2026 fractional step after `H` infinite hang (`H/0.1`, `*/0.5`) -> strict ASCII digit-only integer step parser
  - Oct 11 2026 incomplete `H(min-max)/<step>` bound -> strict range & span validation
  - Oct 31 2026 `__proto__` prototype pollution in `CronFileParser` -> forbidden key rejection in Rust + `Object.create(null)` dictionaries in JS

## Usage

```js
const { CronExpressionParser, CronFileParser } = require('cron-parser-rs');

const expr = CronExpressionParser.parse('30 9 * * 1-5', {
  currentDate: new Date('2026-01-01T00:00:00Z'),
  tz: 'America/New_York',
});

console.log(expr.next().toISOString());
console.log(expr.take(5).map((d) => d.toISOString()));
console.log(expr.takeTimestamps(100)); // raw epoch ms in one native crossing
```

## Benchmarks

Measured with `node demos/bench_cron.mjs` (Node v26.13.1, Apple Silicon, warmed up) against `cron-parser@5.10.7`:

| Scenario | `cron-parser` (JS) | `cron-parser-rs` | Speedup |
| --- | ---: | ---: | ---: |
| `parse + take(1000)` UTC (`*/5 * * * *`) | 4,965.4 us | 122.8 us (113.0 us `takeTimestamps`) | **40.4x** (**43.9x**) |
| `parse + take(500)` `America/New_York` (`30 9 * * 1-5`) | 53,765.4 us | 90.0 us (84.4 us `takeTimestamps`) | **597.4x** (**637.1x**) |
| `parse + take(100)` complex (`0 0 * * 5#3`) UTC | 7,209.9 us | 34.7 us | **207.5x** |
| `parse` 1,000 expressions (`0 15 10 * * 1-5`) | 7,835.6 us | 1,778.9 us | **4.4x** |

## License

MIT
