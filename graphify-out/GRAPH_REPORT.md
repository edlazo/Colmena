# Graph Report - Colmena  (2026-10-15)

## Corpus Check
- 141 files · ~64,208 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 3 file(s) not represented in the graph (top: (none) 2, .css 1)

## Summary
- 1098 nodes · 2951 edges · 56 communities (48 shown, 8 thin omitted)
- Extraction: 91% EXTRACTED · 9% INFERRED · 0% AMBIGUOUS · INFERRED: 254 edges (avg confidence: 0.85)
- Token cost: 88,319 input · 0 output

## Community Hubs (Navigation)
- Freno de emergencia
- Escritura de datos de MIeL
- Horario de sincronización
- Materias y pendientes
- Pantalla de materias
- Cuenta y estructura de la app
- Lectura de HTML
- Sesión e inicio de sesión
- Páginas de MIeL y cliente
- Consulta del panel
- Pantalla del panel
- API del preload
- Base de datos cifrada
- Archivos guardados (freno y credenciales)
- Vuelta de sincronización
- Sesión con freno (tests)
- Captura de muestras
- Archivos y clave en disco
- Sesión con freno
- Bandeja y pendientes
- Pantalla de notificaciones
- Cifrado
- package.json
- Cliente de MIeL
- Historial de notificaciones
- MIeL falso
- Dependencias de desarrollo
- IPC y enlaces
- Migraciones
- Vista del panel
- Tests de almacenamiento
- Encabezados de Chrome
- Glosario: mensajes y foro
- tsconfig base
- README y arquitectura
- Scripts npm
- Sesión de Electron
- Notifier
- Avisos en la app
- Tests del panel
- Tests de recordatorios
- tsconfig web
- Glosario: sincronización
- Tests de notificaciones
- tsconfig node
- Dependencias
- Tests de materias
- Glosario: prácticas
- Glosario: notificaciones
- Entrada del renderer
- Scripts de desarrollo
- Página principal
- Glosario: recordatorios
- Config de electron-vite
- tsconfig raíz

## God Nodes (most connected - your core abstractions)
1. `AppDatabase` - 61 edges
2. `Icon()` - 34 edges
3. `vitest` - 31 edges
4. `Brake` - 28 edges
5. `MielSession` - 27 edges
6. `SyncLoop` - 25 edges
7. `MielStore` - 24 edges
8. `MielClient` - 24 edges
9. `BlobStorage` - 23 edges
10. `ReminderStore` - 21 edges

## Surprising Connections (you probably didn't know these)
- `Fixture MIeL página principal (interno)` --implements--> `Comisión`  [INFERRED]
  fixtures/miel/interno.html → GLOSSARY.md
- `FakeMiel` --references--> `Credentials`  [EXTRACTED]
  tests/fakes.ts → src/core/auth/credential-store.ts
- `account()` --calls--> `DatabaseAccountData`  [EXTRACTED]
  tests/database.test.ts → src/core/db/account-data.ts
- `MemoryStorage` --implements--> `BlobStorage`  [EXTRACTED]
  tests/database.test.ts → src/core/db/database.ts
- `MemoryStorage` --implements--> `BlobStorage`  [EXTRACTED]
  tests/materias.test.ts → src/core/db/database.ts

## Import Cycles
- None detected.

## Hyperedges (group relationships)
- **Ciclo de vida del recordatorio** — glossary_fecha_detectada, glossary_fuente, glossary_recordatorio, glossary_estado_recordatorio, glossary_prorroga [EXTRACTED 1.00]
- **Control de la sincronización con MIeL** — glossary_vuelta, glossary_revision_completa, glossary_horario_de_sincronizacion, glossary_freno_de_emergencia, glossary_pausa_por_errores [EXTRACTED 1.00]
- **Páginas fixture de MIeL** — fixtures_miel_interno_page, fixtures_miel_calendario_page, fixtures_miel_foro_page, fixtures_miel_tema_page, fixtures_miel_mensajes_page, fixtures_miel_mensaje_page, fixtures_miel_practicas_page, fixtures_miel_practica_page [INFERRED 0.95]

## Communities (56 total, 8 thin omitted)

### Community 0 - "Freno de emergencia"
Cohesion: 0.06
Nodes (35): Brake, BRAKE_LIMITS, BrakeError, BrakeOptions, clock(), Listener, localDay(), LOGIN_PATH (+27 more)

### Community 1 - "Escritura de datos de MIeL"
Cohesion: 0.09
Nodes (25): Writer, flag(), MielStore, setSetting(), addSource(), Candidate, deadline(), ManualReminder (+17 more)

### Community 2 - "Horario de sincronización"
Cohesion: 0.08
Nodes (17): summary(), atMinute(), DayPlan, nextDay(), OPEN_DELAY_MS, Pause, PAUSE_MINUTES, PAUSES_AROUND (+9 more)

### Community 3 - "Materias y pendientes"
Cohesion: 0.09
Nodes (22): notIn(), ComisionRow, HistorialRow, Listener, MateriasService, isTeacher(), clock(), dayMonth() (+14 more)

### Community 4 - "Pantalla de materias"
Cohesion: 0.12
Nodes (38): CalendarioTab(), CountdownHex(), Empty(), ForosTab(), MateriaPanel(), MateriasView(), MensajesTab(), NoMaterias() (+30 more)

### Community 5 - "Cuenta y estructura de la app"
Cohesion: 0.13
Nodes (29): react, AccountView(), FollowedMaterias(), SessionState, App(), Section, BrakeBanner(), CLOCK (+21 more)

### Community 6 - "Lectura de HTML"
Cohesion: 0.19
Nodes (31): all(), attr(), BLOCKS, collect(), first(), parseHtml(), richText(), Root (+23 more)

### Community 7 - "Sesión e inicio de sesión"
Cohesion: 0.14
Nodes (11): AccountData, AuthService, describe(), Listener, Credentials, CredentialStore, registerIpc(), AuthState (+3 more)

### Community 8 - "Páginas de MIeL y cliente"
Cohesion: 0.10
Nodes (14): ComisionRow, isCareerSubject(), PRACTICA_STATE, LoginResult, Paths, Evento, MensajeCompleto, MensajeResumen (+6 more)

### Community 9 - "Consulta del panel"
Cohesion: 0.13
Nodes (17): PanelQuery, PanelQueryOptions, practiceLink(), Listener, PanelService, registerPanelIpc(), NewsItem, NewsKind (+9 more)

### Community 10 - "Pantalla del panel"
Cohesion: 0.17
Nodes (30): ChangeCard(), DeliveryList(), NEWS_ICON, NewsList(), NextDelivery(), NoDeliveries(), PanelView(), StatusTag() (+22 more)

### Community 11 - "API del preload"
Cohesion: 0.08
Nodes (6): api, Window, AppApi, Theme, AppSection, Toast

### Community 12 - "Base de datos cifrada"
Cohesion: 0.12
Nodes (5): DatabaseAccountData, sameUser(), AppDatabase, DatabaseSyncHistory, signOut()

### Community 13 - "Archivos guardados (freno y credenciales)"
Cohesion: 0.12
Nodes (8): BrakeData, BrakeStore, FileBrakeStore, FileCredentialStore, isCredentials(), EncryptedFile, MemoryBrakeStore, MemoryBrakeStore

### Community 14 - "Vuelta de sincronización"
Cohesion: 0.09
Nodes (12): IncompleteRoundError, MAX_OPEN_ATTEMPTS, MAX_OPENS_PER_ROUND, PAGE_WAIT_MS, RoundOptions, RoundSummary, shuffle(), Step (+4 more)

### Community 15 - "Sesión con freno (tests)"
Cohesion: 0.11
Nodes (5): MielRequest, MielResponse, InnerSession, StubSession, FakeMiel

### Community 16 - "Captura de muestras"
Cohesion: 0.14
Nodes (17): CapturedPage, CaptureOptions, CaptureReport, captureSamples(), findComisionIds(), OpenedItem, pickMessage(), pickPractica() (+9 more)

### Community 17 - "Archivos y clave en disco"
Cohesion: 0.16
Nodes (8): DatabaseFiles, decodeKey(), openAppDatabase(), SecretFile, FileStorage, isNotFound(), MemorySecret, open()

### Community 18 - "Sesión con freno"
Cohesion: 0.14
Nodes (5): BrakedSession, RequestLog, RequestLogEntry, RequestResult, DatabaseRequestLog

### Community 20 - "Pantalla de notificaciones"
Cohesion: 0.17
Nodes (15): CLOCK, FILTERS, alsoInWindows(), FILTERS, groupByDay(), KIND_STYLE, NotificationFilter, NotificationGroup (+7 more)

### Community 21 - "Cifrado"
Cohesion: 0.16
Nodes (10): HEADER, KEY_BYTES, seal(), UnreadableDataError, unseal(), key, text, materiaDeA (+2 more)

### Community 22 - "package.json"
Cohesion: 0.11
Nodes (17): description, main, name, private, productName, version, css-select, domhandler (+9 more)

### Community 23 - "Cliente de MIeL"
Cohesion: 0.22
Nodes (6): MielClient, parseEstado(), MielError, MielErrorKind, MielSession, clientAnswering()

### Community 24 - "Historial de notificaciones"
Cohesion: 0.15
Nodes (8): Listener, MAX_SEPARATE, NotifierOptions, Shown, AddedNotification, NotificationStore, Row, registerNotificationsIpc()

### Community 25 - "MIeL falso"
Cohesion: 0.18
Nodes (13): app, FAKE_PORT, handle(), internalPage(), logged, newMessages, PAGES, readForm() (+5 more)

### Community 26 - "Dependencias de desarrollo"
Cohesion: 0.13
Nodes (15): devDependencies, electron, electron-vite, @fontsource/roboto, @fontsource-variable/material-symbols-rounded, react, react-dom, @types/node (+7 more)

### Community 27 - "IPC y enlaces"
Cohesion: 0.26
Nodes (8): electron, isMielPath(), createIpc(), Ipc, isField(), registerThemeIpc(), IpcChannel, isTheme()

### Community 28 - "Migraciones"
Cohesion: 0.23
Nodes (9): sql.js, OpenOptions, Row, SettingKey, MIGRATIONS, account(), INSTALL, MemoryStorage (+1 more)

### Community 29 - "Vista del panel"
Cohesion: 0.21
Nodes (11): PendingCard(), count(), DATE, highlightDates(), nextDelivery(), panelSummary(), sameDay(), sourceLabel() (+3 more)

### Community 30 - "Tests de almacenamiento"
Cohesion: 0.20
Nodes (5): vitest, BlobStorage, MemoryStorage, NOW, CountingStorage

### Community 31 - "Encabezados de Chrome"
Cohesion: 0.27
Nodes (10): BRAND_ORDERS, chromeAcceptLanguages(), chromeBrands(), ChromeRequestContext, chromeRequestHeaders(), chromeUserAgent(), GREASE_CHARS, GREASE_VERSIONS (+2 more)

### Community 32 - "Glosario: mensajes y foro"
Cohesion: 0.27
Nodes (11): Fixture MIeL calendario, Fixture MIeL foro de comisión, Fixture MIeL página principal (interno), Fixture MIeL mensaje, Fixture MIeL bandeja de entrada, Fixture MIeL tema del foro, Docente, Fecha detectada (+3 more)

### Community 33 - "tsconfig base"
Cohesion: 0.15
Nodes (12): compilerOptions, isolatedModules, module, moduleResolution, noEmit, noFallthroughCasesInSwitch, noImplicitOverride, noUncheckedIndexedAccess (+4 more)

### Community 34 - "README y arquitectura"
Cohesion: 0.17
Nodes (11): Colmena, Cuenta, MIeL, MIeL falso, Muestras, Especificación (artifact claude.ai), Notificador Universitario (README), npm run capturar (+3 more)

### Community 35 - "Scripts npm"
Cohesion: 0.18
Nodes (11): scripts, build, capturar, dev, dev:auto, dev:fake, fake-miel, postinstall (+3 more)

### Community 38 - "Avisos en la app"
Cohesion: 0.31
Nodes (8): ToastContext, ToastHost(), ToastInput, ToastItem, ToastView(), Tone, TONE_ICON, toneFor()

### Community 39 - "Tests del panel"
Cohesion: 0.33
Nodes (5): MemoryStorage, message(), NOW, reminder(), sql()

### Community 40 - "Tests de recordatorios"
Cohesion: 0.33
Nodes (5): forumPost(), MemoryStorage, message(), practica(), sql()

### Community 41 - "tsconfig web"
Cohesion: 0.22
Nodes (8): compilerOptions, composite, jsx, lib, types, extends, include, ./tsconfig.base.json

### Community 42 - "Glosario: sincronización"
Cohesion: 0.32
Nodes (4): Comisión, Materia, Materia seguida, Etapa 1: solo lectura

### Community 43 - "Tests de notificaciones"
Cohesion: 0.36
Nodes (4): MemoryStorage, message(), reminder(), sql()

### Community 44 - "tsconfig node"
Cohesion: 0.25
Nodes (7): compilerOptions, composite, lib, types, extends, include, ./tsconfig.base.json

### Community 45 - "Dependencias"
Cohesion: 0.29
Nodes (7): dependencies, css-select, domhandler, domutils, parse5, parse5-htmlparser2-tree-adapter, sql.js

### Community 46 - "Tests de materias"
Cohesion: 0.38
Nodes (4): Params, MemoryStorage, reminder(), sql()

### Community 47 - "Glosario: prácticas"
Cohesion: 0.60
Nodes (6): Fixture MIeL detalle de práctica, Fixture MIeL lista de prácticas (portafolio), Corrección, Entrega, Historial de la práctica, Práctica

### Community 48 - "Glosario: notificaciones"
Cohesion: 0.33
Nodes (5): Aviso de Windows, Aviso en la app, Mientras estuvo cerrada, Notificación, Novedad

### Community 49 - "Entrada del renderer"
Cohesion: 0.40
Nodes (3): @fontsource/roboto, @fontsource-variable/material-symbols-rounded, react-dom

### Community 52 - "Glosario: recordatorios"
Cohesion: 0.50
Nodes (3): Fuente, Prórroga, Recordatorio

## Knowledge Gaps
- **21 isolated node(s):** `domutils`, `@types/node`, `@types/react`, `@types/react-dom`, `@types/sql.js` (+16 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 310 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **8 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `vitest` connect `Tests de almacenamiento` to `Freno de emergencia`, `Escritura de datos de MIeL`, `Horario de sincronización`, `Pantalla de materias`, `Lectura de HTML`, `Sesión e inicio de sesión`, `Pantalla del panel`, `Vuelta de sincronización`, `Sesión con freno (tests)`, `Captura de muestras`, `Archivos y clave en disco`, `Pantalla de notificaciones`, `Cifrado`, `package.json`, `Cliente de MIeL`, `IPC y enlaces`, `Migraciones`, `Vista del panel`, `Encabezados de Chrome`, `Tests del panel`, `Tests de recordatorios`, `Tests de notificaciones`, `Tests de materias`?**
  _High betweenness centrality (0.147) - this node is a cross-community bridge._
- **What connects `domutils`, `@types/node`, `@types/react` to the rest of the system?**
  _21 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Freno de emergencia` be split into smaller, more focused modules?**
  _Cohesion score 0.061072261072261075 - nodes in this community are weakly interconnected._
- **Why does `AppDatabase` connect `Base de datos cifrada` to `Escritura de datos de MIeL`, `Materias y pendientes`, `Notifier`, `Tests del panel`, `Páginas de MIeL y cliente`, `Consulta del panel`, `Tests de recordatorios`, `Tests de notificaciones`, `Tests de materias`, `Vuelta de sincronización`, `Captura de muestras`, `Archivos y clave en disco`, `Sesión con freno`, `Cifrado`, `Historial de notificaciones`, `Migraciones`, `Tests de almacenamiento`?**
  _High betweenness centrality (0.082) - this node is a cross-community bridge._
- **Should `Escritura de datos de MIeL` be split into smaller, more focused modules?**
  _Cohesion score 0.09335839598997493 - nodes in this community are weakly interconnected._
- **Why does `SyncLoop` connect `Horario de sincronización` to `Captura de muestras`, `Freno de emergencia`, `IPC y enlaces`, `Cifrado`?**
  _High betweenness centrality (0.034) - this node is a cross-community bridge._
- **Should `Horario de sincronización` be split into smaller, more focused modules?**
  _Cohesion score 0.08144796380090498 - nodes in this community are weakly interconnected._