import { performance } from 'node:perf_hooks';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const upstream = require('cron-parser');
const rs = require('../index.js');

function bench(name, fn, iters = 200) {
  for (let i = 0; i < 20; i += 1) fn(); // warm-up
  const t0 = performance.now();
  for (let i = 0; i < iters; i += 1) fn();
  const elapsed = performance.now() - t0;
  return { name, totalMs: elapsed, usPerOp: (elapsed * 1000) / iters };
}

const optsUtc = { currentDate: new Date('2026-01-01T00:00:00Z'), tz: 'UTC' };
const optsNy = { currentDate: new Date('2026-01-01T00:00:00Z'), tz: 'America/New_York' };

const scenarios = [
  {
    label: 'parse + take(1000) UTC (*/5 * * * *)',
    iters: 50,
    js: () => upstream.CronExpressionParser.parse('*/5 * * * *', optsUtc).take(1000),
    rs: () => rs.CronExpressionParser.parse('*/5 * * * *', optsUtc).take(1000),
    rsTs: () => rs.CronExpressionParser.parse('*/5 * * * *', optsUtc).takeTimestamps(1000),
  },
  {
    label: 'parse + take(500) America/New_York (30 9 * * 1-5)',
    iters: 50,
    js: () => upstream.CronExpressionParser.parse('30 9 * * 1-5', optsNy).take(500),
    rs: () => rs.CronExpressionParser.parse('30 9 * * 1-5', optsNy).take(500),
    rsTs: () => rs.CronExpressionParser.parse('30 9 * * 1-5', optsNy).takeTimestamps(500),
  },
  {
    label: 'parse + take(100) complex (0 0 * * 5#3) UTC',
    iters: 50,
    js: () => upstream.CronExpressionParser.parse('0 0 * * 5#3', optsUtc).take(100),
    rs: () => rs.CronExpressionParser.parse('0 0 * * 5#3', optsUtc).take(100),
    rsTs: () => rs.CronExpressionParser.parse('0 0 * * 5#3', optsUtc).takeTimestamps(100),
  },
  {
    label: 'parse 1,000 expressions (0 15 10 * * 1-5)',
    iters: 20,
    js: () => {
      for (let i = 0; i < 1000; i += 1) {
        upstream.CronExpressionParser.parse('0 15 10 * * 1-5', optsUtc);
      }
    },
    rs: () => {
      for (let i = 0; i < 1000; i += 1) {
        rs.CronExpressionParser.parse('0 15 10 * * 1-5', optsUtc);
      }
    },
  },
];

console.log(`Benchmark: cron-parser-rs vs cron-parser (Node ${process.version})`);
for (const s of scenarios) {
  const j = bench(`${s.label} [JS]`, s.js, s.iters);
  const r = bench(`${s.label} [RS]`, s.rs, s.iters);
  const speedup = (j.usPerOp / r.usPerOp).toFixed(1);
  let line = `${s.label}\n  JS: ${j.usPerOp.toFixed(1)} us/op | RS: ${r.usPerOp.toFixed(1)} us/op (${speedup}x)`;
  if (s.rsTs) {
    const rt = bench(`${s.label} [RS-ts]`, s.rsTs, s.iters);
    const spTs = (j.usPerOp / rt.usPerOp).toFixed(1);
    line += ` | RS takeTimestamps: ${rt.usPerOp.toFixed(1)} us/op (${spTs}x)`;
  }
  console.log(line);
}
