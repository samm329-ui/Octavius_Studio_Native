// The token identifies the installed native audio session. Queued updates keep
// the token they were created with, even when a new session is installed.
let token: string | null = null;
export function getAudioSessionToken(): string | null { return token; }
export function setAudioSessionToken(value: string | null): void { token = value; }
