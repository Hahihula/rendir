Vendored third-party files embedded into the rendir binary.

- vue.global.prod.js: Vue 3.5.46 (npm `vue`), MIT, see LICENSE-vue.
  Source: https://registry.npmjs.org/vue/-/vue-3.5.46.tgz
  Integrity: sha512-0kW5CgfjMPBqmH158049SaE1muufp+K/ZyrwvSEwrwYky6QB7zL2y8kXfruneKb9O12eh0xAJL6CVSpzb9o0Kg==
  Used only as a fallback when a fresh Vue cannot be fetched at build time
  (or with --offline). Update with the same version in VUE_EMBEDDED_VERSION.
