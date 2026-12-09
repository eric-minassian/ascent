import { defineApp } from '@ericminassian/platform/config';

// A static site: the simulator is Rust compiled to WebAssembly and runs in the visitor's browser.
const app = defineApp({
  name: 'ascent',
  description: 'Rocket launch and satellite deployment simulator',
  web: {
    static: 'web/dist',
    build: 'pnpm run build',
    spa: true,
  },
  // Page views, Core Web Vitals and errors, measured in browsers with the platform's script.
  analytics: {},
});

export default app;

declare module '@ericminassian/platform/config' {
  interface Register {
    app: typeof app;
  }
}
