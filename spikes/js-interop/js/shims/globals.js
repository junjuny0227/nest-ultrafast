// Injected into the bundle (esbuild `inject`): the globals Node has and the engines do not.
import { Buffer } from 'buffer';
import process from 'process';

export { Buffer, process };
