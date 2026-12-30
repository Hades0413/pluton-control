import { describe, expect, it } from 'vitest';
import { isAppKey } from './appKey';

describe('keys that identify an app', () => {
  it('are a Google API key in one of the Firebase files, whatever the folder', () => {
    expect(isAppKey('Google API Key', 'app/google-services.json')).toBe(true);
    expect(isAppKey('Google API Key', 'ios/App/GoogleService-Info.plist')).toBe(true);
    expect(isAppKey('google_api_key', 'google-services.json')).toBe(true);
  });

  it('are nothing else', () => {
    expect(isAppKey('Google API Key', 'src/server.ts')).toBe(false);
    expect(isAppKey('Google API Key', 'app/old-google-services.json')).toBe(false);
    expect(isAppKey('Google OAuth Client Secret', 'app/google-services.json')).toBe(false);
    expect(isAppKey('Google API Key', null)).toBe(false);
  });
});
