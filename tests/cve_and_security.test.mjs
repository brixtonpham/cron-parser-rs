import test from 'node:test';
import assert from 'node:assert/strict';
import { performance } from 'node:perf_hooks';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const rs = require('../index.js');

test('CVE-2026-137058: unbounded H/<step> heap exhaustion rejected in <5ms', () => {
  const payloads = [
    'H/999999999999 * * * *',
    'H/2147483647 * * * *',
    'H/1e308 * * * *',
    'H/0 * * * *',
    'H/-5 * * * *',
    'H/61 * * * *',
    '* H/25 * * *',
  ];
  const t0 = performance.now();
  for (const p of payloads) {
    assert.throws(() => rs.CronExpressionParser.parse(p), `should reject ${p}`);
  }
  const elapsed = performance.now() - t0;
  assert.ok(elapsed < 5, `took ${elapsed.toFixed(2)}ms`);
});

test('Nov 16 2026 23-byte fractional step after H infinite hang rejected in <5ms', () => {
  const payloads = [
    'H/0.1 * * * *',
    'H(0-59)/0.5 * * * *',
    'H/1.5 * * * *',
    'H/0.000001 * * * *',
    '*/0.5 * * * *',
    '0-59/0.25 * * * *',
  ];
  const t0 = performance.now();
  for (const p of payloads) {
    assert.throws(() => rs.CronExpressionParser.parse(p), `should reject ${p}`);
  }
  const elapsed = performance.now() - t0;
  assert.ok(elapsed < 5, `took ${elapsed.toFixed(2)}ms`);
});

test('Oct 11 2026 incomplete H(min-max)/<step> bound rejected in <5ms', () => {
  const payloads = [
    'H(0-10)/99 * * * *',
    'H(0-10)/12 * * * *',
    'H(50-10)/5 * * * *',
    'H(0-99)/5 * * * *',
    'H(-1-10)/2 * * * *',
    'H(0-10)/0 * * * *',
    'H(0-10)/ * * * *',
  ];
  const t0 = performance.now();
  for (const p of payloads) {
    assert.throws(() => rs.CronExpressionParser.parse(p), `should reject ${p}`);
  }
  const elapsed = performance.now() - t0;
  assert.ok(elapsed < 5, `took ${elapsed.toFixed(2)}ms`);
});

test('Oct 31 2026 __proto__ prototype pollution in CronFileParser blocked', () => {
  const malicious = [
    '__proto__=polluted',
    'constructor=polluted',
    'prototype=polluted',
    '__PROTO__=polluted',
    'SAFE_VAR=ok',
    '0 0 * * * /bin/true',
  ].join('\n');

  const res = rs.CronFileParser.parse(malicious);
  assert.equal(Object.getPrototypeOf(res.variables), null);
  assert.equal(Object.getPrototypeOf(res.errors), null);
  assert.equal(({}).polluted, undefined);
  assert.equal(res.variables['__proto__'], undefined);
  assert.equal(res.variables.constructor, undefined);
  assert.equal(res.variables.prototype, undefined);
  assert.equal(res.variables.SAFE_VAR, 'ok');
  assert.equal(Object.keys(res.errors).length, 4);
});

test('DoS hardening: impossible dates, oversized expressions, excessive atoms, excessive batch', () => {
  const t0 = performance.now();
  const impossible = rs.CronExpressionParser.parse('0 0 30 2 *', {
    currentDate: new Date('2026-01-01T00:00:00Z'),
    tz: 'UTC',
  });
  assert.throws(() => impossible.next(), /No matching date/);

  assert.throws(() => rs.CronExpressionParser.parse('* '.repeat(3000)));
  assert.throws(() =>
    rs.CronExpressionParser.parse(`${Array(200).fill('1').join(',')} * * * *`),
  );

  const ok = rs.CronExpressionParser.parse('* * * * *');
  assert.throws(() => ok.take(1_000_000), /exceeds maximum/);
  const elapsed = performance.now() - t0;
  assert.ok(elapsed < 25, `DoS checks took ${elapsed.toFixed(2)}ms`);
});
