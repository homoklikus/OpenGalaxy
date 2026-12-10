# gog_protocols

Definicje protobuf protokołów GOG Galaxy z https://github.com/Yepoleb/gog_protocols (licencja CC0, plik LICENSE).
Użyte jako źródło zewnętrzne tam, gdzie analiza binariów dochodzi do ściany: GalaxyCommunication.exe jest zbudowany
z protobuf-lite, więc nie zawiera deskryptorów – tylko tablice nazw enumów. Nazwy typów z tych plików zgadzają się
z tablicami w GalaxyCommunication.exe 2.1.1.90, a układ pól – z nagraniem ruchu Prison Architect ↔ GOG Galaxy
(`analysis/tools/sdk_dekoder.py`). Wiadomości używane przez OpenGalaxy są przepisane ręcznie w `crates/og-core/src/sdk.rs`.
