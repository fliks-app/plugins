# Changelog

## [2.0.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v1.3.0...musicbrainz-v2.0.0) (2026-12-16)


### ⚠ BREAKING CHANGES

* **listenbrainz:** musicbrainz no longer answers popularity, top recordings or trending lists and no longer reads listenbrainzToken.

### Features

* **listenbrainz:** add the ListenBrainz plugin and release musicbrainz 2.0 ([#325](https://github.com/fliks-app/plugins/issues/325)) ([72e6735](https://github.com/fliks-app/plugins/commit/72e67357eee1671a2614e55bac042d86c7fb5851))

## [1.3.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v1.2.0...musicbrainz-v1.3.0) (2026-12-15)


### Features

* **music:** cache artist pages for 30 days in musicbrainz and fanarttv ([#320](https://github.com/fliks-app/plugins/issues/320)) ([b030ab7](https://github.com/fliks-app/plugins/commit/b030ab780ab611de6696c6604a95a1fc87ba271e))

## [1.2.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v1.1.0...musicbrainz-v1.2.0) (2026-12-14)


### Features

* **musicbrainz:** resolve an album from its barcode ([#318](https://github.com/fliks-app/plugins/issues/318)) ([1306825](https://github.com/fliks-app/plugins/commit/13068250a2d189e422263365c92fafa02c9210fc))

## [1.1.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v1.0.2...musicbrainz-v1.1.0) (2026-12-02)


### Features

* **plugins:** offer image candidates from the metadata providers ([#233](https://github.com/fliks-app/plugins/issues/233)) ([64e5636](https://github.com/fliks-app/plugins/commit/64e5636c943be8fecb01fc8519481d01c80c97e4))

## [1.0.2](https://github.com/fliks-app/plugins/compare/musicbrainz-v1.0.1...musicbrainz-v1.0.2) (2026-11-30)


### Bug Fixes

* **musicbrainz:** rank the album pool without live popularity ([#253](https://github.com/fliks-app/plugins/issues/253)) ([4b2a3eb](https://github.com/fliks-app/plugins/commit/4b2a3eb2c433e39588894cb5e796ef104d5e59d0))

## [1.0.1](https://github.com/fliks-app/plugins/compare/musicbrainz-v1.0.0...musicbrainz-v1.0.1) (2026-11-22)


### Bug Fixes

* **plugins:** guest fixes from the plugin audit ([#205](https://github.com/fliks-app/plugins/issues/205)) ([851ea2c](https://github.com/fliks-app/plugins/commit/851ea2c15b46ec3c8ea1669b5fd5566900a23740))

## [1.0.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.7.2...musicbrainz-v1.0.0) (2026-11-19)


### ⚠ BREAKING CHANGES

* every plugin requires fliks >=7.0.0 <8.0.0 and no longer loads on core 6.

### Features

* require fliks &gt;=7.0.0 &lt;8.0.0 and build against the 7.0.0 plugin WIT ([#159](https://github.com/fliks-app/plugins/issues/159)) ([33c68b0](https://github.com/fliks-app/plugins/commit/33c68b0c17d00aa347f5891b39c4116b3e09eeb6))

## [0.7.2](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.7.1...musicbrainz-v0.7.2) (2026-11-16)


### Bug Fixes

* **musicbrainz:** rank a duet under its whole credit and fold hyphen variants ([#157](https://github.com/fliks-app/plugins/issues/157)) ([8275a57](https://github.com/fliks-app/plugins/commit/8275a57cc775fe7d4e10a374a8f52cf5bfffb4b2))

## [0.7.1](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.7.0...musicbrainz-v0.7.1) (2026-11-16)


### Bug Fixes

* **musicbrainz:** require every search word in the title, artist or release ([#155](https://github.com/fliks-app/plugins/issues/155)) ([d040724](https://github.com/fliks-app/plugins/commit/d040724b462f20e5dce44ff9a5c97da8349dea45))

## [0.7.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.6.2...musicbrainz-v0.7.0) (2026-11-16)


### Features

* **musicbrainz:** send release disambiguation, group id and the release of a recording hit ([#153](https://github.com/fliks-app/plugins/issues/153)) ([f1871c7](https://github.com/fliks-app/plugins/commit/f1871c7ec6194ea1d9ae1d3f781203b5cda94664))

## [0.6.2](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.6.1...musicbrainz-v0.6.2) (2026-11-16)


### Bug Fixes

* rebuild every plugin against the new provider interface ([#135](https://github.com/fliks-app/plugins/issues/135)) ([0cfe1ac](https://github.com/fliks-app/plugins/commit/0cfe1acc9424c435f3b752564d2f1b6dda9bb950))

## [0.6.1](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.6.0...musicbrainz-v0.6.1) (2026-11-13)


### Documentation

* **musicbrainz:** document the trending list ([#131](https://github.com/fliks-app/plugins/issues/131)) ([175a0b2](https://github.com/fliks-app/plugins/commit/175a0b2ab45828ad127cdb2d88326e5056f7bb9a))

## [0.6.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.5.1...musicbrainz-v0.6.0) (2026-11-13)


### Features

* **musicbrainz:** serve the week's trending albums, artists and tracks ([#129](https://github.com/fliks-app/plugins/issues/129)) ([bd58111](https://github.com/fliks-app/plugins/commit/bd58111d3b3b5eebe28644c57a03263fc4136502))

## [0.5.1](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.5.0...musicbrainz-v0.5.1) (2026-11-12)


### Bug Fixes

* **musicbrainz:** match a popular track to the studio album, not its single ([#127](https://github.com/fliks-app/plugins/issues/127)) ([245f9d5](https://github.com/fliks-app/plugins/commit/245f9d5d31aa4b967c90c5bb74e2c6a5eadc5046))

## [0.5.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.4.1...musicbrainz-v0.5.0) (2026-11-12)


### Features

* **musicbrainz:** credits carry the artist's top recordings from ListenBrainz ([#125](https://github.com/fliks-app/plugins/issues/125)) ([d0a19db](https://github.com/fliks-app/plugins/commit/d0a19db4bb628cc90a0e76524f074c40937d70ab))

## [0.4.1](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.4.0...musicbrainz-v0.4.1) (2026-11-12)


### Bug Fixes

* **musicbrainz:** rank text searches over a pool of 100 candidates ([#123](https://github.com/fliks-app/plugins/issues/123)) ([a56ce7e](https://github.com/fliks-app/plugins/commit/a56ce7e2c6d3d1dfee7342fa64a80a11c49fa3a3))

## [0.4.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.3.3...musicbrainz-v0.4.0) (2026-11-09)


### Features

* **musicbrainz:** search artists and recordings ([#109](https://github.com/fliks-app/plugins/issues/109)) ([a0c00ad](https://github.com/fliks-app/plugins/commit/a0c00adcbe8944a85883841a558ce52cac09f218))

## [0.3.3](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.3.2...musicbrainz-v0.3.3) (2026-11-09)


### Documentation

* **musicbrainz:** wrap a long readme line ([#107](https://github.com/fliks-app/plugins/issues/107)) ([f663939](https://github.com/fliks-app/plugins/commit/f6639390b9533485e2c5d9bd55d1762da09a4a73))

## [0.3.2](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.3.1...musicbrainz-v0.3.2) (2026-11-09)


### Bug Fixes

* **musicbrainz:** drop the wildcard of the album year filter ([#105](https://github.com/fliks-app/plugins/issues/105)) ([8f9bd23](https://github.com/fliks-app/plugins/commit/8f9bd230483d2e4f73afb128da2064fe38f8d2d4))

## [0.3.1](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.3.0...musicbrainz-v0.3.1) (2026-11-08)


### Bug Fixes

* **music:** official album for ISRC lookups, owned-only playlist mirror ([#102](https://github.com/fliks-app/plugins/issues/102)) ([1e3a4eb](https://github.com/fliks-app/plugins/commit/1e3a4ebfc7bd427f44c961a41841b3e66ae1686c))

## [0.3.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.2.0...musicbrainz-v0.3.0) (2026-11-08)


### Features

* **download,musicbrainz,music-lists:** acquire albums, serve track popularity, add the music lists plugin ([#96](https://github.com/fliks-app/plugins/issues/96)) ([bd7001f](https://github.com/fliks-app/plugins/commit/bd7001f9a9503a31c42ee124786b33be2ba5b957))

## [0.2.0](https://github.com/fliks-app/plugins/compare/musicbrainz-v0.1.0...musicbrainz-v0.2.0) (2026-11-08)


### Features

* **musicbrainz,fanarttv:** add the MusicBrainz and Fanart.tv album providers ([#93](https://github.com/fliks-app/plugins/issues/93)) ([e1db73d](https://github.com/fliks-app/plugins/commit/e1db73dc8c62003b71b923a6b75b217f5f6fe5ae))
