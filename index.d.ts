export interface CronExpressionOptions {
  currentDate?: Date | number | string | CronDate;
  startDate?: Date | number | string | CronDate;
  endDate?: Date | number | string | CronDate;
  tz?: string;
  strict?: boolean;
  hashSeed?: string;
}

export interface CronFieldInfo {
  readonly values: number[];
  readonly isWildcard: boolean;
  readonly hasLastChar?: boolean;
  readonly hasQuestionMarkChar?: boolean;
}

export interface CronFields {
  readonly second: CronFieldInfo;
  readonly minute: CronFieldInfo;
  readonly hour: CronFieldInfo;
  readonly dayOfMonth: CronFieldInfo;
  readonly month: CronFieldInfo;
  readonly dayOfWeek: CronFieldInfo;
}

export declare class CronDate {
  constructor(timestamp?: Date | number | string | CronDate, tz?: string);
  getTime(): number;
  toDate(): Date;
  toISOString(): string;
  toJSON(): string;
  toString(): string;
  getFullYear(): number;
  getMonth(): number;
  getDate(): number;
  getDay(): number;
  getHours(): number;
  getMinutes(): number;
  getSeconds(): number;
  getMilliseconds(): number;
  getUTCFullYear(): number;
  getUTCMonth(): number;
  getUTCDate(): number;
  getUTCDay(): number;
  getUTCHours(): number;
  getUTCMinutes(): number;
  getUTCSeconds(): number;
  getUTCOffset(): number;
}

export declare class CronExpression implements Iterable<CronDate> {
  readonly fields: CronFields;
  command?: string;
  next(): CronDate;
  prev(): CronDate;
  hasNext(): boolean;
  hasPrev(): boolean;
  take(limit: number): CronDate[];
  iterate(steps: number): CronDate[];
  nextN(count: number): CronDate[];
  prevN(count: number): CronDate[];
  takeTimestamps(limit: number): number[];
  reset(newDate?: Date | number | string | CronDate): void;
  includesDate(date: Date | number | string | CronDate): boolean;
  stringify(includeSeconds?: boolean): string;
  toString(): string;
  [Symbol.iterator](): Iterator<CronDate>;
}

export declare class CronExpressionParser {
  static parse(expression: string, options?: CronExpressionOptions): CronExpression;
}

export interface CronFileResult {
  variables: Record<string, string>;
  expressions: CronExpression[];
  errors: Record<string, string>;
}

export declare class CronFileParser {
  static parse(content: string, options?: CronExpressionOptions): CronFileResult;
  static parseFileSync(filePath: string, options?: CronExpressionOptions): CronFileResult;
  static parseFile(filePath: string, options?: CronExpressionOptions): Promise<CronFileResult>;
}

export declare function parseExpression(
  expression: string,
  options?: CronExpressionOptions
): CronExpression;

export default CronExpressionParser;
