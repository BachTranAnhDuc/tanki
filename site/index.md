---
layout: home
hero:
  name: tanki
  text: Terminal reviewer for Anki
  tagline: Architecture and contributor docs — how the app is built and how a review session flows end to end.
  actions:
    - theme: brand
      text: Get started
      link: /guide/getting-started
    - theme: alt
      text: How it works
      link: /architecture/overview
    - theme: alt
      text: Contribute
      link: /contributing/dev-setup
features:
  - title: Driven by AnkiConnect
    details: tanki never touches Anki's database directly — every read and grade goes through the AnkiConnect HTTP API, so scheduling stays exactly what desktop Anki would do.
  - title: One state machine
    details: The whole UI is four Screen variants — Picker, Review, Done, Error — walked by a single event loop in run.rs.
  - title: Terminal-native rendering
    details: Card HTML renders through a CSS-class-to-terminal-style table; images use the kitty graphics protocol where available.
---
