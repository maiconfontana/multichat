const { defineConfig } = require('@playwright/test');
module.exports = defineConfig({
  testDir: './e2e',
  timeout: 15000,
  workers: 2,
  use: { viewport: { width: 1120, height: 740 } },
  projects: ['chromium', 'webkit'].map(browserName => ({
    name: browserName,
    use: { browserName, launchOptions: { executablePath: process.env['MULTICHAT_' + browserName.toUpperCase()] } }
  }))
});
