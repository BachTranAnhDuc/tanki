import { defineConfig } from 'vitepress'
import { withMermaid } from 'vitepress-plugin-mermaid'

export default withMermaid(
  defineConfig({
    title: 'tanki',
    description: 'Architecture and contributor docs for the tanki terminal Anki reviewer',
    base: '/tanki/',
    themeConfig: {
      nav: [
        { text: 'Guide', link: '/guide/getting-started' },
        { text: 'Architecture', link: '/architecture/overview' },
        { text: 'Flows', link: '/flows/review-session' },
        { text: 'Contributing', link: '/contributing/dev-setup' },
      ],
      sidebar: {
        '/guide/': [
          {
            text: 'Guide',
            items: [
              { text: 'Getting started', link: '/guide/getting-started' },
              { text: 'Configuration', link: '/guide/configuration' },
            ],
          },
        ],
        '/architecture/': [
          {
            text: 'Architecture',
            items: [
              { text: 'Overview', link: '/architecture/overview' },
              { text: 'Event loop', link: '/architecture/event-loop' },
              { text: 'App state', link: '/architecture/app-state' },
              { text: 'Rendering pipeline', link: '/architecture/rendering-pipeline' },
              { text: 'Anki client', link: '/architecture/anki-client' },
              { text: 'Media', link: '/architecture/media' },
            ],
          },
        ],
        '/flows/': [
          {
            text: 'Flows',
            items: [
              { text: 'Review session', link: '/flows/review-session' },
              { text: 'Type answer', link: '/flows/type-answer' },
              { text: 'Error & retry', link: '/flows/error-retry' },
            ],
          },
        ],
        '/contributing/': [
          {
            text: 'Contributing',
            items: [
              { text: 'Dev setup', link: '/contributing/dev-setup' },
              { text: 'Adding a screen', link: '/contributing/adding-a-screen' },
            ],
          },
        ],
      },
      socialLinks: [
        { icon: 'github', link: 'https://github.com/BachTranAnhDuc/tanki' },
      ],
    },
    // vitepress-plugin-mermaid's optimizeDeps.include list omits mermaid's own
    // `fastdom` dependency; under pnpm's strict node_modules this transitive
    // dep fails to resolve during dev unless explicitly pre-bundled.
    // See https://github.com/emersonbottero/vitepress-plugin-mermaid/issues/83
    vite: {
      optimizeDeps: {
        include: ['fastdom', 'fastdom/extensions/fastdom-promised.js'],
      },
    },
  }),
)
