import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const upstream = require('cron-parser');
const rs = require('../index.js');

const BASE_OPTS = {
  currentDate: new Date('2026-01-01T00:00:00.000Z'),
  tz: 'UTC',
};

const PARITY_CASES = [
  '*/5 * * * *',
  '0 */2 * * *',
  '15 10 * * 1-5',
  '0 0 1,15 * *',
  '0 0 * JAN,JUN,DEC *',
  '0 0 * * MON-FRI',
  '0 0 * * SUN',
  '0 0 * * 7',
  '0 0 * * 5-7',
  '0 0 L * *',
  '0 0 * * 5L',
  '0 0 * * 5#3',
  '0 0 15 * 1',
  '0 0 15 * ?',
  '0 0 ? * MON',
  '30 15 10 * * *',
  '*/20 * * * * *',
  '0 0 29 2 *',
  '@hourly',
  '@daily',
  '@weekly',
  '@monthly',
  '@yearly',
  '@annually',
  '@weekdays',
  '@weekends',
];

test('differential parity: forward take(10) matches upstream cron-parser', () => {
  for (const expr of PARITY_CASES) {
    const u = upstream.CronExpressionParser.parse(expr, BASE_OPTS);
    const r = rs.CronExpressionParser.parse(expr, BASE_OPTS);
    const uDates = u.take(10).map((d) => d.toISOString());
    const rDates = r.take(10).map((d) => d.toISOString());
    assert.deepEqual(rDates, uDates, `forward mismatch for ${expr}`);
  }
});

test('differential parity: backward take(-10) / prev() matches upstream cron-parser', () => {
  const opts = { currentDate: new Date('2026-06-15T12:34:56.000Z'), tz: 'UTC' };
  for (const expr of [
    '*/5 * * * *',
    '15 10 * * 1-5',
    '0 0 L * *',
    '0 0 * * 5L',
    '0 0 * * 5#3',
    '0 0 15 * 1',
    '30 15 10 * * *',
    '@monthly',
  ]) {
    const u = upstream.CronExpressionParser.parse(expr, opts);
    const r = rs.CronExpressionParser.parse(expr, opts);
    const uDates = u.take(-10).map((d) => d.toISOString());
    const rDates = r.take(-10).map((d) => d.toISOString());
    assert.deepEqual(rDates, uDates, `backward mismatch for ${expr}`);
  }
});

test('differential parity: IANA timezones & DST transitions', () => {
  const tzCases = [
    ['30 2 * * *', '2026-03-08T00:00:00-05:00', 'America/New_York'],
    ['30 1 * * *', '2026-11-01T00:00:00-04:00', 'America/New_York'],
    ['0 9 * * 1-5', '2026-03-27T00:00:00Z', 'Europe/London'],
    ['0 0 * * *', '2026-01-01T00:00:00Z', 'Asia/Tokyo'],
    ['15 8 * * *', '2026-10-03T00:00:00Z', 'Australia/Sydney'],
  ];
  for (const [expr, cur, tz] of tzCases) {
    const opts = { currentDate: new Date(cur), tz };
    const u = upstream.CronExpressionParser.parse(expr, opts);
    const r = rs.CronExpressionParser.parse(expr, opts);
    const uDates = u.take(6).map((d) => d.toISOString());
    const rDates = r.take(6).map((d) => d.toISOString());
    assert.deepEqual(rDates, uDates, `TZ mismatch for ${expr} in ${tz}`);
  }
});

test('differential parity: startDate/endDate bounds, hasNext, hasPrev, reset, includesDate', () => {
  const opts = {
    currentDate: new Date('2026-01-01T00:00:00.000Z'),
    startDate: new Date('2025-12-31T23:50:00.000Z'),
    endDate: new Date('2026-01-01T00:12:00.000Z'),
    tz: 'UTC',
  };
  const r = rs.CronExpressionParser.parse('*/5 * * * *', opts);
  assert.equal(r.hasNext(), true);
  assert.equal(r.next().toISOString(), '2026-01-01T00:05:00.000Z');
  assert.equal(r.next().toISOString(), '2026-01-01T00:10:00.000Z');
  assert.equal(r.hasNext(), false);
  assert.throws(() => r.next(), /Out of the timespan/);

  r.reset();
  assert.equal(r.hasPrev(), true);
  assert.equal(r.prev().toISOString(), '2025-12-31T23:55:00.000Z');
  assert.equal(r.prev().toISOString(), '2025-12-31T23:50:00.000Z');
  assert.equal(r.hasPrev(), false);
  assert.throws(() => r.prev(), /Out of the timespan/);

  assert.equal(r.includesDate(new Date('2026-01-01T00:15:00.000Z')), true);
  assert.equal(r.includesDate(new Date('2026-01-01T00:14:00.000Z')), false);
});

test('extended W token (15W, LW), Jenkins H determinism, stringify, legacy aliases, CronFileParser', async () => {
  // 2026-01-17 is Saturday -> 17W is Friday Jan 16; 2026-01-31 is Saturday -> LW is Friday Jan 30
  const w = rs.CronExpressionParser.parse('0 0 17W * *', BASE_OPTS);
  assert.equal(w.next().toISOString(), '2026-01-16T00:00:00.000Z');
  const lw = rs.CronExpressionParser.parse('0 0 LW * *', BASE_OPTS);
  assert.equal(lw.next().toISOString(), '2026-01-30T00:00:00.000Z');

  // Jenkins H deterministic across runs with same seed
  const h1 = rs.CronExpressionParser.parse('H/15 * * * *', { ...BASE_OPTS, hashSeed: 'svc-a' });
  const h2 = rs.CronExpressionParser.parse('H/15 * * * *', { ...BASE_OPTS, hashSeed: 'svc-a' });
  assert.deepEqual(
    h1.take(4).map((d) => d.toISOString()),
    h2.take(4).map((d) => d.toISOString()),
  );

  // Legacy parseExpression + iterate + nextN + prevN
  const leg = rs.parseExpression('*/10 * * * *', BASE_OPTS);
  assert.equal(leg.stringify(), '*/10 * * * *');
  assert.equal(leg.stringify(true), '0 */10 * * * *');
  const batch = leg.nextN(3);
  assert.equal(batch.length, 3);
  assert.equal(batch[0].toISOString(), '2026-01-01T00:10:00.000Z');
  assert.equal(leg.prevN(1)[0].toISOString(), '2026-01-01T00:20:00.000Z');

  // CronFileParser.parse, parseFileSync, parseFile
  const crontab = [
    '# comment',
    'MAILTO=ops@example.com',
    'CRON_TZ=UTC',
    '0 0 * * * /usr/local/bin/backup.sh',
    '@hourly /usr/local/bin/check.sh',
    'bad cron line',
  ].join('\n');
  const parsed = rs.CronFileParser.parse(crontab, BASE_OPTS);
  assert.equal(parsed.variables.MAILTO, 'ops@example.com');
  assert.equal(parsed.expressions.length, 2);
  assert.equal(parsed.expressions[0].command, '/usr/local/bin/backup.sh');
  assert.equal(Object.keys(parsed.errors).length, 1);

  const tmpFile = path.join(os.tmpdir(), `cron-parser-rs-test-${process.pid}.crontab`);
  fs.writeFileSync(tmpFile, crontab, 'utf8');
  try {
    const syncRes = rs.CronFileParser.parseFileSync(tmpFile, BASE_OPTS);
    assert.equal(syncRes.expressions.length, 2);
    const asyncRes = await rs.CronFileParser.parseFile(tmpFile, BASE_OPTS);
    assert.equal(asyncRes.expressions.length, 2);
  } finally {
    fs.unlinkSync(tmpFile);
  }
});
