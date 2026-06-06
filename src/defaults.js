/** Application identity — must match the GApplication ID registered with the desktop. */
export const APP_ID = 'io.github.inogo.GwriteAssistant';

/** Default provider key. Must match a Provider variant key in model.js. */
export const DEFAULT_PROVIDER = 'ollama';

export const DEFAULT_ENDPOINT = 'http://localhost:11434';
export const OPENAI_DEFAULT_ENDPOINT = 'https://api.openai.com/v1';
export const DEFAULT_MODEL = 'mistral:latest';
export const DEFAULT_REWRITE_MODE = 'clarity';

export const DEFAULT_TEMPERATURE = 0.2;
export const SAMPLING_TOP_P = 0.9;

export const HTTP_CONNECT_TIMEOUT_SECS = 10;
export const CONNECTION_TEST_TIMEOUT_SECS = 20;
export const REWRITE_TIMEOUT_SECS = 120;

export const NUM_PREDICT_MIN = 512;
export const NUM_PREDICT_MAX = 2048;
