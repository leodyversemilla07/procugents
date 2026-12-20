import process from 'node:process';
import { defineConfig } from '@playwright/test';
export default defineConfig({
    testDir: './tests/e2e',
    workers: 1,
    use: {
        baseURL: process.env.APP_URL ?? 'http://127.0.0.1:8000',
        launchOptions: { executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox'] },
        httpCredentials: process.env.API_KEY ? { username: 'procugents', password: process.env.API_KEY } : undefined,
    },
});
