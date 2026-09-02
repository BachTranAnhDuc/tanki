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
        { text: 'Flows', link: '/flows/startup' },
        { text: 'Contributing', link: '/contributing/dev-setup' },
        { text: 'Code Walkthrough', link: '/walkthrough/' },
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
              { text: 'Startup', link: '/flows/startup' },
              { text: 'Picker load', link: '/flows/picker-load' },
              { text: 'Review session', link: '/flows/review-session' },
              { text: 'Grade / suspend / undo', link: '/flows/grade-suspend-undo' },
              { text: 'Type answer', link: '/flows/type-answer' },
              { text: 'Image render', link: '/flows/image-render' },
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
        '/walkthrough/': [
          {
            text: 'Entry & core',
            items: [
              { text: 'Overview', link: '/walkthrough/' },
              { text: 'main.rs + lib.rs', link: '/walkthrough/entry-point' },
              { text: 'run.rs', link: '/walkthrough/run' },
              { text: 'config.rs', link: '/walkthrough/config' },
              { text: 'error.rs', link: '/walkthrough/error' },
            ],
          },
          {
            text: 'app/',
            items: [
              { text: 'mod.rs', link: '/walkthrough/app/index' },
              { text: 'state.rs', link: '/walkthrough/app/state' },
              { text: 'state.rs — review actions', link: '/walkthrough/app/review-actions' },
              { text: 'deck_tree.rs', link: '/walkthrough/app/deck-tree' },
              { text: 'fake.rs', link: '/walkthrough/app/fake' },
            ],
          },
          {
            text: 'anki/',
            items: [
              { text: 'mod.rs', link: '/walkthrough/anki/index' },
              { text: 'client.rs', link: '/walkthrough/anki/client' },
              { text: 'types.rs', link: '/walkthrough/anki/types' },
            ],
          },
          {
            text: 'render/',
            items: [
              { text: 'mod.rs', link: '/walkthrough/render/index' },
              { text: 'html.rs', link: '/walkthrough/render/html' },
              { text: 'class_style.rs', link: '/walkthrough/render/class-style' },
              { text: 'theme.rs', link: '/walkthrough/render/theme' },
              { text: 'typeans.rs', link: '/walkthrough/render/typeans' },
              { text: 'media_refs.rs', link: '/walkthrough/render/media-refs' },
              { text: 'code.rs', link: '/walkthrough/render/code' },
            ],
          },
          {
            text: 'media/',
            items: [
              { text: 'mod.rs', link: '/walkthrough/media/index' },
              { text: 'images.rs', link: '/walkthrough/media/images' },
              { text: 'audio.rs', link: '/walkthrough/media/audio' },
            ],
          },
          {
            text: 'ui/',
            items: [
              { text: 'mod.rs', link: '/walkthrough/ui/index' },
              { text: 'Layout helpers', link: '/walkthrough/ui/layout-helpers' },
              { text: 'Picker screen', link: '/walkthrough/ui/picker' },
              { text: 'Review screen', link: '/walkthrough/ui/review' },
              { text: 'Done & error screens', link: '/walkthrough/ui/done-and-error' },
            ],
          },
        ],
      },
      socialLinks: [
        { icon: 'github', link: 'https://github.com/BachTranAnhDuc/tanki' },
      ],
      // Every page describes `src/` from a reading of it, so every page can
      // drift. Stated once here rather than repeated per section index —
      // `flows/` has no index page to carry it.
      footer: {
        message:
          'Pages describe <code>src/</code> as read while writing. Where a page and the source disagree, the source is correct — the page is stale and worth a fix.',
      },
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
