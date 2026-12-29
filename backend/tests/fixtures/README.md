# Fixtures

Answers of the external services for the tests. The build environment had no access to the services, so nothing here was recorded with the credentials of this app.

| File | Origin |
| --- | --- |
| `discogs/search_*.json`, `discogs/versions_1000.json`, `discogs/release_249504.json` | Recorded answers from the test suite of [Discogs-API](https://github.com/lizmat/Discogs-API), reduced to a few results and without user names |
| `discogs/versions_42476.json`, `discogs/release_7445961.json`, `discogs/search_masters.json` | Written by hand from the recorded search results, same structure as the recorded files |
| `musicbrainz/*.json` | Written by hand, structure from the tests of [musicbrainz-server](https://github.com/metabrainz/musicbrainz-server) and [mb-solr](https://github.com/metabrainz/mb-solr) |
| `lastfm/album.json` | Recorded XML answer from the test suite of [pylast](https://github.com/pylast/pylast), converted to the JSON form. Text under CC BY-SA |
| `wikipedia/nevermind.json` | Written by hand, structure from the MediaWiki documentation |
| `openrouter/*.json` | Written by hand, structure from the official TypeScript SDK |

`vinyl-verwaltung check-sources` tests the real services with the configured credentials.
