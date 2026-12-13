'use strict';

const fs = require('node:fs');
const fsp = require('node:fs/promises');
const { NativeCron, parseCrontabNative } = require('./native.js');

const FORBIDDEN_KEYS = new Set(['__proto__', 'constructor', 'prototype']);
const MAX_CRONTAB_BYTES = 10 * 1024 * 1024;

function toEpochMs(value, name) {
  if (value === undefined || value === null) {
    return undefined;
  }
  if (value instanceof CronDate) {
    return value.getTime();
  }
  if (value instanceof Date) {
    const ms = value.getTime();
    if (!Number.isFinite(ms)) {
      throw new Error(`Invalid ${name}: invalid Date`);
    }
    return ms;
  }
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) {
      throw new Error(`Invalid ${name}: non-finite number`);
    }
    return value;
  }
  if (typeof value === 'string') {
    const ms = Date.parse(value);
    if (!Number.isFinite(ms)) {
      throw new Error(`Invalid ${name}: unparseable date string`);
    }
    return ms;
  }
  throw new Error(`Invalid ${name}: expected Date, number, string, or CronDate`);
}

function normalizeOptions(options) {
  if (!options || typeof options !== 'object') {
    return undefined;
  }
  const out = {};
  if (options.currentDate !== undefined) {
    out.currentDateMs = toEpochMs(options.currentDate, 'currentDate');
  }
  if (options.startDate !== undefined) {
    out.startDateMs = toEpochMs(options.startDate, 'startDate');
  }
  if (options.endDate !== undefined) {
    out.endDateMs = toEpochMs(options.endDate, 'endDate');
  }
  if (options.tz !== undefined && options.tz !== null) {
    if (typeof options.tz !== 'string') {
      throw new Error('Invalid tz: expected string');
    }
    out.tz = options.tz;
  }
  if (options.strict !== undefined) {
    out.strict = Boolean(options.strict);
  }
  if (options.hashSeed !== undefined && options.hashSeed !== null) {
    out.hashSeed = String(options.hashSeed);
  }
  return out;
}

const dtfCache = new Map();
function getLocalParts(ms, tz) {
  const d = new Date(ms);
  if (!tz || tz === 'UTC' || tz === 'Etc/UTC' || tz === 'GMT' || tz === 'Z') {
    return {
      year: d.getUTCFullYear(),
      month: d.getUTCMonth(),
      day: d.getUTCDate(),
      dow: d.getUTCDay(),
      hour: d.getUTCHours(),
      minute: d.getUTCMinutes(),
      second: d.getUTCSeconds(),
      ms: d.getUTCMilliseconds(),
    };
  }
  let fmt = dtfCache.get(tz);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat('en-US', {
      timeZone: tz,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      weekday: 'short',
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
      hourCycle: 'h23',
    });
    if (dtfCache.size > 128) {
      dtfCache.clear();
    }
    dtfCache.set(tz, fmt);
  }
  const parts = fmt.formatToParts(d);
  let year = 0;
  let month = 1;
  let day = 1;
  let hour = 0;
  let minute = 0;
  let second = 0;
  let dow = 0;
  const dowMap = { Sun: 0, Mon: 1, Tue: 2, Wed: 3, Thu: 4, Fri: 5, Sat: 6 };
  for (const p of parts) {
    switch (p.type) {
      case 'year':
        year = Number(p.value);
        break;
      case 'month':
        month = Number(p.value) - 1;
        break;
      case 'day':
        day = Number(p.value);
        break;
      case 'hour':
        hour = Number(p.value) % 24;
        break;
      case 'minute':
        minute = Number(p.value);
        break;
      case 'second':
        second = Number(p.value);
        break;
      case 'weekday':
        dow = dowMap[p.value] ?? 0;
        break;
      default:
        break;
    }
  }
  return { year, month, day, dow, hour, minute, second, ms: d.getUTCMilliseconds() };
}

class CronDate {
  constructor(timestamp, tz = 'UTC') {
    const ms =
      timestamp === undefined || timestamp === null
        ? Date.now()
        : toEpochMs(timestamp, 'timestamp');
    this._ms = ms;
    this._tz = tz || 'UTC';
  }

  getTime() {
    return this._ms;
  }

  toDate() {
    return new Date(this._ms);
  }

  toISOString() {
    return new Date(this._ms).toISOString();
  }

  toJSON() {
    return this.toISOString();
  }

  toString() {
    return new Date(this._ms).toString();
  }

  getFullYear() {
    return getLocalParts(this._ms, this._tz).year;
  }

  getMonth() {
    return getLocalParts(this._ms, this._tz).month;
  }

  getDate() {
    return getLocalParts(this._ms, this._tz).day;
  }

  getDay() {
    return getLocalParts(this._ms, this._tz).dow;
  }

  getHours() {
    return getLocalParts(this._ms, this._tz).hour;
  }

  getMinutes() {
    return getLocalParts(this._ms, this._tz).minute;
  }

  getSeconds() {
    return getLocalParts(this._ms, this._tz).second;
  }

  getMilliseconds() {
    return new Date(this._ms).getUTCMilliseconds();
  }

  getUTCFullYear() {
    return new Date(this._ms).getUTCFullYear();
  }

  getUTCMonth() {
    return new Date(this._ms).getUTCMonth();
  }

  getUTCDate() {
    return new Date(this._ms).getUTCDate();
  }

  getUTCDay() {
    return new Date(this._ms).getUTCDay();
  }

  getUTCHours() {
    return new Date(this._ms).getUTCHours();
  }

  getUTCMinutes() {
    return new Date(this._ms).getUTCMinutes();
  }

  getUTCSeconds() {
    return new Date(this._ms).getUTCSeconds();
  }

  getUTCOffset() {
    const p = getLocalParts(this._ms, this._tz);
    const localAsUtc = Date.UTC(p.year, p.month, p.day, p.hour, p.minute, p.second);
    const utcSec = Math.floor(this._ms / 1000) * 1000;
    return Math.round((localAsUtc - utcSec) / 60000);
  }
}

class CronExpression {
  constructor(nativeCron) {
    this._native = nativeCron;
    this._tz = nativeCron.tzName();
    this._fieldsCache = null;
  }

  get fields() {
    if (!this._fieldsCache) {
      const f = this._native.fields();
      this._fieldsCache = Object.freeze({
        second: Object.freeze({ values: f.second, isWildcard: f.secondWildcard }),
        minute: Object.freeze({ values: f.minute, isWildcard: f.minuteWildcard }),
        hour: Object.freeze({ values: f.hour, isWildcard: f.hourWildcard }),
        dayOfMonth: Object.freeze({
          values: f.dayOfMonth,
          isWildcard: f.dayOfMonthWildcard,
          hasLastChar: f.dayOfMonthLast,
          hasQuestionMarkChar: f.dayOfMonthQuestion,
        }),
        month: Object.freeze({ values: f.month, isWildcard: f.monthWildcard }),
        dayOfWeek: Object.freeze({
          values: f.dayOfWeek,
          isWildcard: f.dayOfWeekWildcard,
          hasQuestionMarkChar: f.dayOfWeekQuestion,
        }),
      });
    }
    return this._fieldsCache;
  }

  next() {
    return new CronDate(this._native.nextMs(), this._tz);
  }

  prev() {
    return new CronDate(this._native.prevMs(), this._tz);
  }

  hasNext() {
    return this._native.hasNext();
  }

  hasPrev() {
    return this._native.hasPrev();
  }

  take(limit) {
    if (!Number.isInteger(limit)) {
      throw new Error('take(limit) requires an integer');
    }
    const timestamps = this._native.takeMs(limit);
    const out = new Array(timestamps.length);
    for (let i = 0; i < timestamps.length; i += 1) {
      out[i] = new CronDate(timestamps[i], this._tz);
    }
    return out;
  }

  /** Legacy v4 alias for take(steps). */
  iterate(steps) {
    return this.take(steps);
  }

  /** Single-crossing batch API returning raw epoch milliseconds (or CronDate[]). */
  nextN(count) {
    if (!Number.isInteger(count) || count < 0) {
      throw new Error('nextN(count) requires a non-negative integer');
    }
    return this.take(count);
  }

  prevN(count) {
    if (!Number.isInteger(count) || count < 0) {
      throw new Error('prevN(count) requires a non-negative integer');
    }
    return this.take(-count);
  }

  /** Ultra-fast single-crossing batch returning raw epoch milliseconds (number[]). */
  takeTimestamps(limit) {
    if (!Number.isInteger(limit)) {
      throw new Error('takeTimestamps(limit) requires an integer');
    }
    return this._native.takeMs(limit);
  }

  reset(newDate) {
    const ms = newDate === undefined ? undefined : toEpochMs(newDate, 'newDate');
    this._native.reset(ms);
  }

  includesDate(date) {
    const ms = toEpochMs(date, 'date');
    return this._native.includesDateMs(ms);
  }

  stringify(includeSeconds = false) {
    return this._native.stringify(Boolean(includeSeconds));
  }

  toString() {
    return this.stringify(false);
  }

  [Symbol.iterator]() {
    return {
      next: () => {
        if (!this.hasNext()) {
          return { done: true, value: undefined };
        }
        return { done: false, value: this.next() };
      },
    };
  }
}

class CronExpressionParser {
  static parse(expression, options) {
    if (typeof expression !== 'string') {
      throw new Error('Invalid cron expression: expected string');
    }
    const nativeOpts = normalizeOptions(options);
    const native = NativeCron.parse(expression, nativeOpts);
    return new CronExpression(native);
  }
}

function pairsToSafeDict(pairs, filterForbidden) {
  const out = Object.create(null);
  if (!Array.isArray(pairs)) {
    return out;
  }
  for (const { key, value } of pairs) {
    if (filterForbidden && FORBIDDEN_KEYS.has(key.toLowerCase())) {
      continue;
    }
    Object.defineProperty(out, key, {
      value,
      writable: true,
      enumerable: true,
      configurable: true,
    });
  }
  return out;
}

class CronFileParser {
  static parse(content, options) {
    if (typeof content !== 'string') {
      throw new Error('Invalid crontab content: expected string');
    }
    const nativeOpts = normalizeOptions(options);
    const res = parseCrontabNative(content, nativeOpts);
    const expressions = res.entries.map((entry) => {
      const exprOpts = { ...(options || {}) };
      if (!exprOpts.tz && entry.tz) {
        exprOpts.tz = entry.tz;
      }
      const expr = CronExpressionParser.parse(entry.expression, exprOpts);
      expr.command = entry.command;
      return expr;
    });
    return {
      variables: pairsToSafeDict(res.variables, true),
      expressions,
      errors: pairsToSafeDict(res.errors, false),
    };
  }

  static parseFileSync(filePath, options) {
    const st = fs.statSync(filePath);
    if (st.size > MAX_CRONTAB_BYTES) {
      throw new Error(`Crontab file size ${st.size} exceeds maximum ${MAX_CRONTAB_BYTES} bytes`);
    }
    const content = fs.readFileSync(filePath, 'utf8');
    return CronFileParser.parse(content, options);
  }

  static async parseFile(filePath, options) {
    const st = await fsp.stat(filePath);
    if (st.size > MAX_CRONTAB_BYTES) {
      throw new Error(`Crontab file size ${st.size} exceeds maximum ${MAX_CRONTAB_BYTES} bytes`);
    }
    const content = await fsp.readFile(filePath, 'utf8');
    return CronFileParser.parse(content, options);
  }
}

function parseExpression(expression, options) {
  return CronExpressionParser.parse(expression, options);
}

module.exports = {
  CronDate,
  CronExpression,
  CronExpressionParser,
  CronFileParser,
  parseExpression,
  default: CronExpressionParser,
};
