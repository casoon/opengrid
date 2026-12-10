// @ts-check
import casoonPages from '@casoon/pages-theme';
import { defineConfig } from 'astro/config';

// Project page: https://casoon.github.io/opengrid/ — `base` is the GitHub Pages path.
export default defineConfig({
  site: 'https://casoon.github.io/opengrid',
  base: '/opengrid/',
  integrations: [
    casoonPages({
      name: 'opengrid',
      casoon: { path: '/datenbank-entwicklung/', label: 'Datenbank-Entwicklung' },
      description:
        'A portable Rust/WASM data and query engine, with an accessible data grid, table and pivot delivered as Web Components.',
      tagline: 'Rust/WASM data grid as Web Components',
      repo: 'casoon/opengrid',
      version: '1.0.0-rc.1',
      license: 'MIT OR Apache-2.0',
      // Project branding (files in public/brand/); everything else stays the theme's default.
      accent: { light: '#3d5fd6', dark: '#8ea5f5' },
      favicon: {
        svg: 'brand/favicon.svg',
        ico: 'brand/favicon.ico',
        appleTouch: 'brand/apple-touch-icon.png',
      },
      logo: { light: 'brand/logo.svg', dark: 'brand/logo-dark.svg' },
      ogImage: 'brand/og.png',
      packages: [
        { label: 'npm', href: 'https://www.npmjs.com/package/@casoon/opengrid' },
        { label: 'crates.io', href: 'https://crates.io/crates/opengrid-server' },
        { label: 'Live demos', href: 'https://og-vanilla.casoon.dev/' },
      ],
      mdxComponents: './src/mdx-components.ts',
      docsGroups: {
        overview: 'Overview',
        'getting-started': 'Getting started',
        guides: 'Guides',
      },
      // CHANGELOG.md writes `## [x.y.z] — date` (em dash) and has package-prefixed releases;
      // the theme reads `## [x.y.z] - YYYY-MM-DD`. The docs link the file on GitHub instead.
      changelog: false,
      // The examples need the WASM modules in a browser; the first-look page runs them live.
      showcase: false,
      // The live demos run on their own site; the few elements run in this page are at `/first-look/`.
      nav: [{ label: 'Demos', href: 'https://og-vanilla.casoon.dev/' }],
    }),
  ],
});
