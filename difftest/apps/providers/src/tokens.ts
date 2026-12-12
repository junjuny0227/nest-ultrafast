export const CONFIG = 'CONFIG';
export const PREFIX = Symbol('PREFIX');
export const APP_NAME = 'APP_NAME';
export const EVENTS = 'EVENTS';
export const COUNTER_OPTIONS = Symbol('COUNTER_OPTIONS');

export interface AppConfig {
  env: string;
  retries: number;
  tags: string[];
}

export interface CounterOptions {
  name: string;
  start: number;
  step?: number;
}

export interface Flags {
  beta: boolean;
  limit: number;
}
