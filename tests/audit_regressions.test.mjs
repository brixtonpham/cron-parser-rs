import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const upstream = require('cron-parser');
const rs = require('../index.js');

test('strict mode enforces 6 fields and rejects presets', () => {
  assert.throws(() => rs.CronExpressionParser.parse('*/5 * * * *', { strict: true }));
  assert.throws(() => rs.CronExpressionParser.parse('@daily', { strict: true }));
  const ok = rs.CronExpressionParser.parse('0 */5 * * * *', {
    strict: true,
    currentDate: new Date('2026-01-01T00:00:00Z'),
    tz: 'UTC',
  });
  assert.equal(ok.next().toISOString(), '2026-01-01T00:05:00.000Z');
});

test('CronDate local timezone getters & getUTCOffset match America/New_York', () => {
  const expr = rs.CronExpressionParser.parse('30 9 * * 1-5', {
    currentDate: new Date('2026-01-05T00:00:00Z'),
    tz: 'America/New_York',
  });
  const d = expr.next();
  assert.equal(d.getFullYear(), 2026);
  assert.equal(d.getMonth(), 0);
  assert.equal(d.getDate(), 5);
  assert.equal(d.getHours(), 9);
  assert.equal(d.getMinutes(), 30);
  assert.equal(d.getSeconds(), 0);
  assert.equal(d.getUTCHours(), 14);
  assert.equal(d.getUTCOffset(), -300);
});

test('P0-1: extreme out-of-range dates rejected without i64::MIN overflow', () => {
  assert.throws(() => rs.CronExpressionParser.parse('* * * * *', { currentDate: -1e30 }));
  assert.throws(() => rs.CronExpressionParser.parse('* * * * *', { currentDate: 1e30 }));
  const c = rs.CronExpressionParser.parse('* * * * *');
  assert.throws(() => c.reset(-1e30));
  assert.throws(() => c.reset(Number.NaN));
});

test('P0-2: CronFileParser preserves literal __proto__/constructor/prototype error keys safely', () => {
  const res = rs.CronFileParser.parse('__proto__\nconstructor\nprototype\n');
  assert.equal(Object.getPrototypeOf(res.errors), null);
  assert.equal(Object.keys(res.errors).length, 3);
  assert.ok(Object.prototype.hasOwnProperty.call(res.errors, '__proto__'));
  assert.ok(Object.prototype.hasOwnProperty.call(res.errors, 'constructor'));
  assert.ok(Object.prototype.hasOwnProperty.call(res.errors, 'prototype'));
});

test('P0-3: new CronDate(null) produces a valid date instead of Invalid Date', () => {
  const d = new rs.CronDate(null, 'UTC');
  assert.ok(Number.isFinite(d.getTime()));
  assert.match(d.toISOString(), /^\d{4}-\d{2}-\d{2}T/);
});

test('P1-4: DST fall-back repeated hour next() & prev() match upstream cron-parser v5', () => {
  // Starting inside repeated hour (06:00Z = 01:00 EST)
  const opts1 = { currentDate: new Date('2026-11-01T06:00:00Z'), tz: 'America/New_York' };
  const u1 = upstream.CronExpressionParser.parse('*/15 * * * *', opts1).take(3).map((d) => d.toISOString());
  const r1 = rs.CronExpressionParser.parse('*/15 * * * *', opts1).take(3).map((d) => d.toISOString());
  assert.deepEqual(r1, u1);

  // Backward across repeated hour from 07:00Z (02:00 EST)
  const opts2 = { currentDate: new Date('2026-11-01T07:00:00Z'), tz: 'America/New_York' };
  const u2 = upstream.CronExpressionParser.parse('*/30 * * * *', opts2).take(-4).map((d) => d.toISOString());
  const r2 = rs.CronExpressionParser.parse('*/30 * * * *', opts2).take(-4).map((d) => d.toISOString());
  assert.deepEqual(r2, u2);
});

test('P1-5: startDate enforced in next() and endDate enforced in prev()', () => {
  const fwd = rs.CronExpressionParser.parse('0 0 * * *', {
    currentDate: new Date('2026-01-01T00:00:00Z'),
    startDate: new Date('2026-01-10T00:00:00Z'),
    tz: 'UTC',
  });
  assert.equal(fwd.next().toISOString(), '2026-01-11T00:00:00.000Z');

  const bwd = rs.CronExpressionParser.parse('0 0 * * *', {
    currentDate: new Date('2026-01-20T00:00:00Z'),
    endDate: new Date('2026-01-10T00:00:00Z'),
    tz: 'UTC',
  });
  assert.equal(bwd.prev().toISOString(), '2026-01-09T00:00:00.000Z');
});

test('P1-6: DST spring-forward prev() skips non-existent gap wall time', () => {
  const opts = { currentDate: new Date('2026-03-08T08:00:00Z'), tz: 'America/New_York' };
  const u = upstream.CronExpressionParser.parse('30 2 * * *', opts).prev().toISOString();
  const r = rs.CronExpressionParser.parse('30 2 * * *', opts).prev().toISOString();
  assert.equal(r, u);
  assert.equal(r, '2026-03-07T07:30:00.000Z');
});

test('P1-7: stringify(false) omits seconds even on 6-field expressions', () => {
  const e = rs.CronExpressionParser.parse('30 5 12 * * *');
  assert.equal(e.stringify(false), '5 12 * * *');
  assert.equal(e.stringify(true), '30 5 12 * * *');
});

test('P1-9: CronFileParser supports 6-field lines in strict mode', () => {
  const res = rs.CronFileParser.parse('0 */5 * * * * /bin/true\n', {
    strict: true,
    currentDate: new Date('2026-01-01T00:00:00Z'),
    tz: 'UTC',
  });
  assert.equal(Object.keys(res.errors).length, 0);
  assert.equal(res.expressions.length, 1);
  assert.equal(res.expressions[0].next().toISOString(), '2026-01-01T00:05:00.000Z');
});

test('P1-10: DayOfWeek H(5-7), H(7-7), and 7/2 preserve Sunday properly', () => {
  const h77 = rs.CronExpressionParser.parse('0 0 * * H(7-7)', {
    currentDate: new Date('2026-01-01T00:00:00Z'),
    tz: 'UTC',
  });
  assert.deepEqual(h77.fields.dayOfWeek.values, [0]);

  const h57 = rs.CronExpressionParser.parse('0 0 * * H(5-7)/1', {
    currentDate: new Date('2026-01-01T00:00:00Z'),
    tz: 'UTC',
  });
  assert.deepEqual(h57.fields.dayOfWeek.values, [0, 5, 6]);

  const s7 = rs.CronExpressionParser.parse('0 0 * * 7/2', {
    currentDate: new Date('2026-01-01T00:00:00Z'),
    tz: 'UTC',
  });
  assert.deepEqual(s7.fields.dayOfWeek.values, [0]);
});

test('P2-12: take() and takeTimestamps() reject non-integer limits', () => {
  const c = rs.CronExpressionParser.parse('* * * * *');
  assert.throws(() => c.take(Number.NaN));
  assert.throws(() => c.take(1.5));
  assert.throws(() => c.takeTimestamps(Number.POSITIVE_INFINITY));
});
