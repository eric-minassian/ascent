import { deploymentState } from '@ericminassian/platform/e2e';
import { defineConfig, devices } from '@playwright/test';

// Browser tests (`pnpm test:e2e`). CI runs them with BASE_URL set: against each PR's preview, and
// against production after each deploy. Without BASE_URL they run against `pnpm dev`.
const port = Number(process.env.PORT ?? 5391);
const baseURL = process.env.BASE_URL ?? `http://localhost:${port}`;

export default defineConfig({
  testDir: 'e2e',
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  // Each test flies two or three missions with WebGL drawn in software (SwiftShader): the H3
  // ones have taken 50-60 s on CI runners.
  timeout: 90_000,
  use: {
    baseURL,
    storageState: deploymentState(),
    trace: 'retain-on-failure',
  },
  // Headless Chromium has no GPU; WebGL comes from SwiftShader.
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        launchOptions: { args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader'] },
      },
    },
  ],
  webServer: process.env.BASE_URL
    ? undefined
    : { command: `PORT=${port} pnpm dev`, url: baseURL, reuseExistingServer: true, timeout: 300_000 },
});
