import { defineConfig } from '@playwright/test';

/** The example accounts' password. It exists in the throwaway database that tools/serve.sh makes, and nowhere else. */
export const PASSWORD = 'browser-tests-only-1';

/**
 * Chromium, and with E2E_ENGINES=all Firefox and WebKit too, as ./test-all.sh runs them.
 * E2E_FIREFOX names a Firefox to start when the installed build isn't the one this version of Playwright looks for.
 */
const engines = process.env.E2E_ENGINES === 'all' ? (['chromium', 'firefox', 'webkit'] as const) : (['chromium'] as const);

export default defineConfig({
    testDir: 'e2e',
    workers: 1,
    reporter: 'list',
    timeout: 60_000,
    expect: { timeout: 10_000 },
    use: { baseURL: 'http://127.0.0.1:8931' },
    projects: engines.map((browserName) => ({
        name: browserName,
        use: {
            browserName,
            launchOptions:
                browserName === 'firefox' && process.env.E2E_FIREFOX ? { executablePath: process.env.E2E_FIREFOX } : {},
        },
    })),
    webServer: {
        command: './tools/serve.sh',
        url: 'http://127.0.0.1:8931/admin/login',
        reuseExistingServer: false,
        timeout: 900_000,
        env: { SITE_PASSWORD: PASSWORD },
    },
});
