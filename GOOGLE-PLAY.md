# ERPlora → Google Play (canal Android único de cliente)

**Decisión vigente (ADR-0180, 2026-08-01, confirmada por ADR-0196, 2026-08-03):** Android es
la **MISMA app Tauri** de este repo, bajo la identidad única **`com.erplora.app`**
(ADR-0160). ADR-0180 revierte el §3 de ADR-0160 —que había sacado el Tauri-Android de
[`tauri-release.yml`](.github/workflows/tauri-release.yml)— y devuelve el build aquí:
job **`build-android`**. ADR-0196 remata la dirección: **la app Kotlin de
`ERPlora-Bridge-android` muere**, y con ella el bridge como proceso aparte.

> Una **release** es un push a `main` con una versión nueva en `src-tauri/tauri.conf.json` (README,
> «CI/CD»); ya no hay tags `v*` a mano: el tag lo crea la propia release al terminar.

> ✅ **El job `publish-play` ya existe** en este workflow y el AAB sale firmado del pipeline. Lo
> que falta es trámite, no cableado — ver «Estado real» aquí abajo. Seguimiento: erplora-old/hub#984 (hub#308
> se consolidó ahí). Las referencias `hub#N` y `saas#N` sin organización de este documento son del producto viejo
> (`erplora-old/hub`, `erplora-old/saas`); las del producto nuevo llevan `ERPlora/`.

Sigue vigente la decisión de canal (2026-07-16): Android de cara al cliente se distribuye
**SOLO por Google Play** (UE; confianza; todos los terminales objetivo tienen Play). La
landing no ofrece APK: el endpoint de descarga del SaaS hace **redirect 302** a Play
(saas#707).

## Estado real (consola: 2026-08-19; canal de CI y cuenta del revisor: 2026-10-28; ficha pública y versiones: 2026-11-11)

| Pieza | Estado |
| --- | --- |
| Cuenta de desarrollador | **Organization account** ✅ — exenta del closed testing obligatorio (12 testers/14 días), puede ir a producción directa |
| Ficha `com.erplora.app` | Creada; app id `4974793613374910910` |
| Primera subida manual | Hecha (registra la upload key). En la consola hay `1001003 (1.1.3)` en *Closed testing - Alpha* |
| Formularios | **Los 10 completos** y en «Ready to send for review»: content rating, target audience 18+, privacy policy, ads, data safety, health apps, government apps, financial features, advertising ID, sign in details |
| Cuenta para el revisor | Declarada («ERPlora reviewer account», usuario + contraseña + instrucciones). Desde el 2026-10-28 lleva en el SaaS la marca «Cuenta de revisión de tienda» (`User.is_store_review_account`, ACCOUNTS-F49, ERPlora/saas#137) y su dirección está verificada por el admin de erplora.com |
| Envío a revisión | El 2026-08-19 **nunca se había hecho**: `Submission activity` estaba vacío, los 14 cambios llevaban desde el 14/08 guardados sin enviar y la app seguía en `Draft` como `com.erplora.app (unreviewed)`. **Después se hizo:** la ficha pública `play.google.com/store/apps/details?id=com.erplora.app` existe (200 el 2026-11-11) y enseña la **1.1.28**, «Updated on Sep 19, 2026» |
| Versiones en Play (2026-11-11) | La ficha pública sigue en la **1.1.28**, que no conoce el acceso por `/launch` del SaaS nuevo (app#11). La 1.1.34 (run `42366729655`) y la 1.1.35 (run `42509814446`) se subieron por la CI al track `internal` (no hay Variable `PLAY_TRACK`); la 1.1.32 y la 1.1.33 no llegaron (su `publish-play` falló). La ficha pública no enseña ninguna de ellas: la promoción a Producción es manual (ver «Lo que YA está hecho») |
| Guardia del revisor (paso 0) | ✅ `OK` contra producción el 2026-10-28: la cuenta entra, su negocio `restaurante-demo-play` está `active` y abre en `https://restaurante-demo-play.erplora.com` con 26 módulos. Desde que la entrada de producción pide reCAPTCHA (2026-12-11) sale en rojo `login_rejected … (recaptcha_failed)`: la cuenta la comprueba una persona en un navegador y lo apunta en `PLAY_REVIEWER_CHECKED_VERSION` para la versión que se publica |
| `PLAY_PACKAGE_NAME` / `PLAY_SERVICE_ACCOUNT_JSON` | ✅ Existen en `ERPlora/app` (2026-10-28): `PLAY_PACKAGE_NAME=com.erplora.app` volvió ese día y el secret ya estaba, igual que `PLAY_REVIEWER_EMAIL`, `PLAY_REVIEWER_HUB` y `PLAY_REVIEWER_PASSWORD` → `publish-play` corre en cada release |
| `RELEASE_CHANNELS_PENDING` | ✅ Borrada el 2026-10-28: ningún canal pendiente. La Store, Play y S3 publican en cada release y un fallo de cualquiera la pone en rojo |

> **2026-10-27 — Play apagado; 2026-10-28 — reactivado.** La release 1.1.31 (run `40557564120`)
> cayó en `publish-play`: la guardia del paso 0 salió `signup_open` y el negocio del revisor
> `restaurante-demo-play` no estaba activo. Entonces `RELEASE_CHANNELS_PENDING` solo excusaba
> un job **saltado**, no uno fallido, así que se borró la Variable `PLAY_PACKAGE_NAME` de
> `ERPlora/app`: el job se saltó y el gate pasó avisando. Desde app#7 un canal pendiente ya no corre
> (paso 3) y la guardia ya no tiene `signup_open` (paso 0).
>
> El 2026-10-28 se reactivó. ERPlora/saas#137 (de ERPlora/saas#132) trajo la marca «Cuenta de
> revisión de tienda» (ACCOUNTS-F49); el admin de erplora.com se la puso a la cuenta del revisor y
> marcó su dirección como verificada, porque se creó el 15/10 sin verificar y el código de
> confirmación no llegaba (el correo de producción salía por SES, en sandbox: README de ERPlora/aws, «SES fuera
> del sandbox»; desde el 2026-11-10 sale por el SMTP de OVH, ERPlora/aws#67). La guardia salió `OK` contra producción con el negocio `active`, se volvió a poner
> `PLAY_PACKAGE_NAME=com.erplora.app` (paso 3) y se borró `RELEASE_CHANNELS_PENDING` (paso 4). Desde
> entonces, cada versión nueva en `src-tauri/tauri.conf.json` que llega a `main` publica también en
> Play.
>
> **2026-10-31 — encender el canal no publicó nada (app#11).** La reactivación del 28/10 no subió la
> versión: el tag `v1.1.31` ya existía, así que cada push posterior se paró en «Version gate» y Play se
> quedó con la **1.1.28** (ficha pública: «Updated on Sep 19, 2026»), que no conoce el acceso por
> `/launch` del SaaS nuevo: al pulsar «Sign in» sale «This page is not available in the app.» y nadie
> que instale la app desde Play entra, tampoco el revisor de Google. El arreglo (app#5 y app#6) ya iba
> en la 1.1.31; lo que faltaba era una versión nueva. La **1.1.32** tenía que publicarlo, pero su
> `publish-play` falló (run `41201817578`: la API de Google Play no estaba activada en el proyecto de la
> service account), igual que el de la 1.1.33 (run `41931983087`: el servicio en primer plano sin declarar,
> app#23). **La 1.1.34 fue la primera que llegó** (run `42366729655`, 2026-11-07), y después la 1.1.35: `publish-play`
> las sube al track `internal` (no hay Variable `PLAY_TRACK`) y las envía a revisión. **A la ficha pública solo
> llega cuando se promociona a Producción en Play Console**, a mano (la service account solo tiene
> «Release to testing tracks»; ver la advertencia de «Lo que YA está hecho»); el 2026-11-11 la ficha pública seguía en
> la 1.1.28. La 1.1.34 fue la primera versión
> que llegó a Play con el micrófono (`RECORD_AUDIO`, app#4), que la app ya no declara (app#124; ver
> «Formularios de Play que dependen de un permiso»). Se comprueba instalando desde Play y entrando con
> la cuenta del revisor hasta abrir su negocio `restaurante-demo-play`.

**Orden que queda**, y no se salta ninguno:

0. **Antes de subir la versión, una persona comprueba a mano la cuenta del revisor y lo apunta para
   esa versión.** En un navegador normal, entra en `https://erplora.com` con `PLAY_REVIEWER_EMAIL` y
   su contraseña (las credenciales que usa Google), comprueba que llega a su negocio
   (`PLAY_REVIEWER_HUB`), que «Abrir» la lleva al hub y que el hub carga con sus módulos, y al
   terminar cierra la sesión del hub (el plan Gratis cubre un dispositivo a la vez: una sesión
   olvidada deja al revisor parado en el Acceso del hub). Si todo va bien, apunta la versión que se
   va a publicar, exactamente como `X.Y.Z`, sin `v` ni espacios, y después sube `version` en
   `src-tauri/tauri.conf.json` a esa misma versión:

   ```bash
   gh variable set PLAY_REVIEWER_CHECKED_VERSION --repo ERPlora/app --body 1.1.42
   ```

   Cuando `publish-play` publica esa versión no inicia sesión él mismo: lo dice en el log
   («reviewer account checked by a person for 1.1.42») y solo comprueba que el hub responde
   `/readyz`, que no pasa por la entrada (`scripts/ci/play-reviewer-check.py`). Con la Variable
   vacía, o con otra versión, corre la guardia de abajo como siempre, y hoy sale en rojo. Así la
   confirmación caduca sola con cada versión y no se puede quedar puesta por descuido.

   **Por qué a mano:** la entrada de erplora.com está protegida contra bots (el cortafuegos y
   reCAPTCHA) y no admite inicios de sesión automáticos. La guardia sale en rojo `login_rejected …
   (recaptcha_failed)` aunque la cuenta esté bien, y un navegador automático ni siquiera llega a la
   página de entrada. Esa protección no se debilita para la publicación.

   **La guardia automática de la cuenta del revisor** (hub#1718) sigue en el repo para cuando haya
   una forma automática válida de entrar:

   ```bash
   python3 scripts/ci/play-reviewer-preflight.py
   ```

   Vale el `python3` del sistema: arranca con Python 3.9 o posterior (el que trae macOS), no solo
   con el 3.12 de la CI; su test lo fija (app#12).

   Entra con `PLAY_REVIEWER_EMAIL`/`PLAY_REVIEWER_PASSWORD` del `.env` de la raíz —las mismas
   credenciales que recorre Google— y hace el mismo camino que el revisor en la plataforma nueva
   (desde el 2026-10-14: el SaaS nuevo, `ERPlora/saas`, en `erplora.com`, y el Hub nuevo, `ERPlora/hub`, en
   `https://<slug>.erplora.com`):
   login de allauth headless (`/_allauth/browser/v1/auth/login`, con CSRF), lista de negocios
   (`/api/hubs/businesses`), `/readyz` del hub, el salto «Abrir» (`/auth/login` del hub →
   `/hub-login/` del SaaS → `/auth/callback`) y las apps que ve dentro (`/api/me`). **Para el envío**
   si la cuenta no entra, si no tiene negocio, si `PLAY_REVIEWER_HUB` nombra un hub que no es suyo o
   que el SaaS no deja abrir, si el hub no responde `status: ok`, si no le abre sesión o si dentro
   no ve ningún módulo. Todos son el mismo rechazo: el revisor no ve la app. **Sale en rojo si
   faltan las credenciales**, nunca en verde por no poder comprobarlo, y en rojo `code_required` si
   la cuenta entra con su contraseña pero erplora.com le pide el código que manda por correo
   (`login_by_code`, o `verify_email` si el correo aún no está verificado): el revisor de Google no
   puede leer ese buzón, así que la cuenta tiene que estar marcada como cuenta de revisión en el
   SaaS (ERPlora/saas#132). La guardia solo llama al login (`…/auth/login`), que nunca da de alta a
   nadie —el alta es otra puerta, `…/auth/signup`, que no toca—, tenga el SaaS el alta abierta o no
   (app#7). `/readyz` del Hub es del servicio, no de un hub: qué hub existe y se puede abrir lo
   dice el SaaS. Al terminar, acabe en verde o en rojo, **cierra la sesión que abrió en el hub**
   (`POST /auth/logout`): el negocio del revisor está en el plan Gratis, que cubre un dispositivo a
   la vez, y una sesión olvidada deja la siguiente entrada con la cuenta (la pasada siguiente o el
   revisor de Google) parada en el Acceso del hub, que pregunta si cerrar la del otro dispositivo.
   Si no la puede cerrar, sale en rojo `hub_session_left_open`. Si es otro dispositivo el que tiene
   el negocio ocupado (el Android del revisor, alguien que probó la cuenta), hace lo que haría el
   revisor en esa página de Acceso: «Entrar igualmente» (`GET` y `POST /auth/entry` del hub), que
   cierra la sesión de ese dispositivo, y dice cuál era; al terminar cierra también la suya, así que
   el negocio queda libre para el revisor. Solo si el hub no le deja entrar igualmente sale en rojo
   `hub_session_refused`. Si falla, se arregla el hub o la variable y se vuelve a correr: **no se
   envía con esto en rojo.** Con el canal de CI encendido (pasos 3 y 4) la corre además el job `publish-play`
   antes de subir cada release que nadie ha comprobado a mano para su versión (hub#1888).

1. **Hecho** (antes del 2026-09-19; la fecha exacta no se ve desde fuera de la consola): enviar a revisión el lote
   de la Alpha cerrada (botón «Submit N changes for review»).
2. **Hecho** (la ficha pública enseña la 1.1.28, «Updated on Sep 19, 2026»): crear release de **Producción** y
   enviarla también. Hasta que Producción estuvo LIVE, `play.google.com/store/apps/details?id=com.erplora.app`
   respondía **404**; el 2026-11-11 responde 200. Lo que queda abierto es otra cosa: promocionar a Producción una
   versión que deje entrar con el SaaS nuevo (la 1.1.34 o posterior, hoy solo en `internal`).
3. **Hecho el 2026-10-28** (`PLAY_PACKAGE_NAME` volvió ese día; el secret y las tres del revisor ya
   estaban). Se deja el procedimiento por si hubiera que rehacerlo.
   Service account (invitada en Play Console con «Release to testing tracks») → secret
   `PLAY_SERVICE_ACCOUNT_JSON` + Variable `PLAY_PACKAGE_NAME` **en el repo `ERPlora/app`**
   (`gh secret set -R ERPlora/app PLAY_SERVICE_ACCOUNT_JSON < service-account.json`,
   `gh variable set -R ERPlora/app PLAY_PACKAGE_NAME --body com.erplora.app`): las Variables de la
   organización con visibilidad privada NO llegan a un repo público. En el MISMO repo: Variables
   `PLAY_REVIEWER_EMAIL` y `PLAY_REVIEWER_HUB` + secret `PLAY_REVIEWER_PASSWORD` (los valores del
   `.env`). Mientras `play` siga en `RELEASE_CHANNELS_PENDING`, `publish-play` **no corre** aunque
   todo esto esté puesto (app#7): el orden entre ellas da igual y ninguna release se pone roja por
   Play. Con el canal encendido, el job comprueba la cuenta del revisor antes de subir (paso 0): con
   la versión apuntada en `PLAY_REVIEWER_CHECKED_VERSION` solo necesita `PLAY_REVIEWER_HUB`; sin
   ella corre la guardia, que sin las tres sale en rojo `missing_credentials` (hub#1888); sin
   `PLAY_SERVICE_ACCOUNT_JSON`, en rojo nombrándolo.
4. **Hecho el 2026-10-28**: `play` era el último canal pendiente, así que se borró la Variable entera.
   Quitar **`play`** de `RELEASE_CHANNELS_PENDING` cuando el paso 0 salga en verde con la cuenta del
   revisor (marcada como cuenta de revisión en el SaaS, ERPlora/saas#132, y con su negocio activo).
   Es lo que enciende el canal: desde la release siguiente `publish-play` corre, y un fallo suyo pone
   la release en rojo, como cualquier canal vivo. Una release que ya salió sin Play no se repite: se
   publica con la siguiente versión, o, si la run sigue a medias, `gh run rerun <run> --failed`.
   **Encender el canal no publica nada por sí solo**: si la última versión ya tiene tag, el mismo
   cambio que lo enciende sube `version` en `src-tauri/tauri.conf.json`. El 2026-10-28 no se hizo y
   Play siguió con la 1.1.28, que no deja entrar con el acceso nuevo (app#11).
5. Mergear el cambio del SaaS que retira el APK de Android (`store_url_for`), **solo cuando el
   paso 2 esté LIVE**: antes mandaría al usuario a un 404 de Google. **Hecho en el SaaS nuevo:** `ERPlora/saas` no
   reparte el APK (Android no está en `_APP_PLATFORM_FILES` de `public/appdist.py`) y `store_url_for` de
   `public/downloads.py` manda Android a la ficha de Play mientras `GOOGLE_PLAY_LISTING_LIVE` esté encendido (lo está
   por defecto y la tarea de prod no lo cambia).

## Requisitos

- **Cuenta de ORGANIZACIÓN verificada.** Las cuentas org están **EXENTAS** del requisito de
  closed testing (12 testers/14 días, solo cuentas personales) → **producción directa**.
- **AAB obligatorio + Play App Signing**: Google custodia la app signing key; nuestra
  keystore (alias `erplora`, ADR-0053) actúa de **upload key** (registro por-app; reseteable
  vía soporte). Verificar expiración (`keytool -list -v`, > 22-oct-2033) + copia fuera de
  GitHub.
- **Target API 36** desde el 31-ago-2026 (apps nuevas y updates).
- **La PRIMERA subida del AAB es MANUAL** en Play Console (requisito de Google) y es la que
  **registra la upload key**.
- **versionCode monotónico**: `major*1e6 + minor*1e3 + patch` → **1.0.0 = 1000000** (la serie
  arranca en 1.0.0, ADR-0160). Lo fija el Gradle, no el que calcula Tauri (ADR-0180 §4): en
  Play es una puerta de un solo sentido.
- **Símbolos nativos dentro del AAB.** Sin ellos Play avisa en cada subida («This App Bundle contains
  native code, and you've not uploaded debug symbols») y enseña los cierres y los ANR del Rust sin
  nombres de función (app#163). El tipo de compilación `release` de
  `src-tauri/gen/android/app/build.gradle.kts` lleva `ndk { debugSymbolLevel = "SYMBOL_TABLE" }`,
  `ndkVersion` es el NDK que instala la release (el plugin de Gradle no lee `NDK_HOME`) y
  `keepDebugSymbols` va solo en la variante `debug`, por `androidComponents`: escrito dentro de
  `getByName("debug")`, como lo genera Tauri, llega también a la release, que sale sin recortar y sin
  símbolos. La release rechaza el AAB que no los lleve (paso «Check native debug symbols in the AAB»,
  `scripts/ci/aab-debug-symbols.sh`).
- **Los permisos los dicen los dos `AndroidManifest.xml`** (el del plugin, en
  `crates/tauri-plugin-erplora-android/android/src/main/`, y el de `src-tauri/gen/android`): son la
  fuente, consúltalos en vez de fiarte de una lista aquí. Los que exigen algo en Play Console, en
  «Formularios de Play que dependen de un permiso».
- **Ningún servicio en primer plano.** Play no publica una versión con un permiso
  `FOREGROUND_SERVICE*` sin declararlo en Play Console con un vídeo del servicio funcionando y pasar
  una revisión manual (la 1.1.33 se paró ahí, run `41931983087`). La app no lo necesita: mantiene la
  pantalla encendida mientras está abierta, como los TPV del mercado. Desde la 1.1.36 no lo declara
  (ERPlora/app#36), lo comprueba `src-tauri/tests/android_local_network.rs` en los dos manifiestos y
  la release rechaza el APK que lo lleve (paso «Check hardware permissions on the APK», sobre el
  manifiesto fusionado).
- **Sin micrófono.** La app no declara `RECORD_AUDIO`, `MODIFY_AUDIO_SETTINGS` ni
  `android.hardware.microphone` (ERPlora/app#124). ERPlora solo recibe texto: para hablar, la persona usa
  el micrófono del teclado del dispositivo (flujo `BASE-F93` del Hub), y la vista web de la app rechaza el
  micrófono y la cámara a cualquier página. Lo comprueba `src-tauri/tests/android_local_network.rs` en los
  dos manifiestos.

## Formularios de Play que dependen de un permiso

Un permiso nuevo en el manifiesto puede exigir rellenar algo en Play Console **antes** de enviar a
revisión la versión que lo lleva: sin ello Google la rechaza o la para. Lo hace Ioan en la consola.

El micrófono, que la app ya no declara (ver «Sin micrófono»), deja un paso en la consola:

- **Quitar el audio de *App content › Data safety*** (tipo **Audio › Voice or sound recordings**),
  cuando la primera versión sin micrófono sea la que está publicada en Play: mientras una versión
  publicada lo declare, el formulario lo sigue contando. La política de privacidad ya no habla de dictado
  ni de lectura en voz alta: no hay que cambiarla.

## La comprobación del instalador de Play (tablets preparadas)

Con la **protección automática** de Play («Automatic protection», que el explorador de app bundles
enseña como *installer check*), cada versión lleva una comprobación que corre al abrir la app: si no la
instaló Google Play, pide conseguirla en Google Play. En una tablet sin cuenta de Google eso abre Play con
«Iniciar sesión» y la app se cierra (ERPlora/app#126, con la 1.1.37 bajada de la consola como «APK
universal firmado»). Una tablet que entregamos preparada (flujo `HUB_APP-F35`) necesita la copia firmada
por Play **sin** esa comprobación: es la única que Google Play actualiza después, cuando el cliente pone su
cuenta. La de la página de descargas se abre, pero va firmada con otra clave y Play no la actualiza.

Lo que dice la ayuda de Google («Prevent unauthorized redistribution with automatic protection»):

- Apagarla en la consola vale **para una versión**: al preparar la versión, en las mejoras del app bundle,
  «Turn off protection for this release». La siguiente versión que se sube vuelve a llevarla. Las nuestras
  las sube `publish-play` por la API, sin pasar por esa pantalla.
- La copia firmada por Play sin protección se saca de dos maneras: por la Play Developer API
  (`generatedapks`), o de una versión subida con la protección apagada (Latest releases and bundles › la
  versión › Downloads).
- Internal app sharing no lleva protección, pero firma con su propia clave: Play no actualizaría esa copia.

Lo que toca en la consola, y lo hace Ioan:

1. En **Protected with Play** (App integrity) › Automatic protection, apagar la protección automática de la
   app, si la consola lo deja para la app entera. Desde la versión siguiente, el «APK universal firmado» del
   explorador de app bundles sale sin la comprobación.
2. Si solo deja apagarla versión a versión, la copia sin protección se saca por la API (`generatedapks`), con
   la cuenta de servicio de la publicación (`PLAY_SERVICE_ACCOUNT_JSON`).
3. Se comprueba en una tablet sin cuenta de Google: instalada por cable (`scripts/prepare-tablet.sh`) y abierta,
   ERPlora enseña su pantalla de entrada en vez de Google Play.

## Cableado

| Pieza | Dónde |
| --- | --- |
| Build del AAB | este repo, [`tauri-release.yml`](.github/workflows/tauri-release.yml) job `build-android` |
| Subida a S3 (AWS, OIDC) | ídem, job `upload-s3` |
| Publicación en Play | ídem, job **`publish-play`** — gateado por la Variable `PLAY_PACKAGE_NAME` (vacía = saltado) y saltado también mientras `play` esté en `RELEASE_CHANNELS_PENDING` (app#7); corre en cada release desde el 2026-10-28 |
| Cuenta del revisor antes de subir | ídem, paso de `publish-play` con `scripts/ci/play-reviewer-check.py`: la confirmación a mano de `PLAY_REVIEWER_CHECKED_VERSION` si es la versión que se publica (y el `/readyz` del hub), o la guardia `scripts/ci/play-reviewer-preflight.py` |
| Redirect 302 a Play | SaaS `public/downloads.py::store_url_for` + settings `GOOGLE_PLAY_LISTING_LIVE` (si la ficha existe) y `GOOGLE_PLAY_APP_ID` (otro `applicationId`; vacío = `com.erplora.app`) |

## Lo que YA está hecho

No se repite en «Orden que queda» porque no queda: se deja escrito para que nadie lo rehaga.

1. **Ficha única `com.erplora.app`** creada en Play Console.
2. **Primera subida manual** del AAB al track `internal` — es la que registra la upload key
   (keystore ADR-0053) y activa Play App Signing. Con ella se quemó el `versionCode` `1000000`.
3. **Formularios**: Data safety · content rating IARC · privacy policy · target audience · ads ·
   screenshots + feature graphic 1024×500 + icono 512×512. Los 10, completos.
4. **Job `publish-play`** cableado en este repo, con el AAB firmado y verificado (`jarsigner`) y
   `changesNotSentForReview: false` (hub#984) para que la release envíe a revisión de verdad.
5. **Canal de CI encendido** (2026-10-28): pasos 3 y 4 de «Orden que queda», que se quedan escritos
   como procedimiento por si hubiera que rehacerlos.

⚠️ **La promoción `internal` → `production` sigue siendo MANUAL, y automatizarla no es solo
cuestión de confianza.** `publish-play` sube con `status: completed`, o sea **rollout al 100% de
golpe**: poner `PLAY_TRACK=production` creyendo que se remata la automatización mandaría cada release,
sin probar, a **todas las cajas a la vez**. Para automatizarla hace falta antes un rollout
escalonado (`status: inProgress` + `userFraction`), que hoy no está cableado.

## Verificación

- `bundletool build-apks --mode=universal` + instalar en dispositivo real: la webview carga el
  Hub y la impresora de **red** imprime (TCP:9100). El Bluetooth Classic SPP que ADR-0180 había
  retirado **volvió** para Android (ADR-0204, hub#388, `BluetoothSpp.kt` en
  `crates/tauri-plugin-erplora-android`): verificar también contra una impresora `bluetooth:{mac}`
  emparejada.
- ADR-0180 deja la validación en **dispositivo real sobre una LAN con impresora** como puerta
  —el emulador no puede darla, su red es NAT— junto con la actualización OTA por encima del
  APK instalado.
- Producción: instalar desde Play en dispositivo limpio; la siguiente release llega como
  update OTA de Play.

## Riesgos conocidos

- Los permisos de runtime son **parte del producto**, no empaquetado (ADR-0180 §2): sin
  `ACCESS_LOCAL_NETWORK` el descubrimiento devuelve `[]` —indistinguible de «no hay
  impresoras»— y sin `POST_NOTIFICATIONS` la comanda entra en cocina sin avisar. Ninguno de
  los dos da error. Dónde se pide cada uno, a día de hoy:
  - **Notificaciones** (hub#1732): al darse de alta este equipo como **puesto de impresión** y,
    de reserva, antes de la **primera comanda** (una pantalla de KDS sin impresora no se da de
    alta). Lleva **frase propia antes** del diálogo de Android, y la respuesta se recuerda antes
    de abrirlo, así que no se vuelve a preguntar sola. Si se deniega, la pantalla **Sistema**
    dice que los avisos están apagados y ofrece volver a pedirlo o abrir los Ajustes.
  - **Red local**: no se declara mientras la app apunte a la API 36, y Android 17 se la concede
    sola con el permiso de internet, sin diálogo (ERPlora/app#195). Solo una instalación que la
    tenía declarada (hasta la 1.1.44) se queda sin ella al pasar a Android 17: a esa la app se la
    pide a Android, en frío, al buscar impresoras o al darle la WiFi a una impresora. Cuando la
    app apunte a la API 37 habrá que declararla y pedirla con frase propia;
    `src-tauri/tests/android_local_network.rs` y el paso «Check hardware permissions on the APK»
    de la release lo exigen en los dos sentidos.
  - **Bluetooth** (`BLUETOOTH_CONNECT`, desde Android 12): la app lo pide a Android, en frío, al
    buscar impresoras, porque sin él Android no deja leer las impresoras Bluetooth emparejadas. Un
    «no» deja la búsqueda con las de red, y el tique por Bluetooth se rechaza con
    `bluetooth_permission_denied` sin preguntar, para no cortar el cobro.
  - **Ubicación**, en dos sitios. Cuando una página de un módulo la pide (hoy `attendance`, para fichar
    cerca del local), la pide el WebView (wry), y solo se concede a páginas de ERPlora
    (`WebPermissionGate.kt`): una página ajena cargada en la ventana recibe un «no» aunque el permiso
    de Android esté concedido. Y la pide la propia app al elegir una marca WiFi en «Configurar mi
    impresora de red» (`currentWifi` de `PrinterNetworkCommands.kt`): Android solo da el nombre de la
    WiFi en la que está el dispositivo a una app con la ubicación precisa, y la app lo usa para rellenar
    la red del negocio. Si se niega, el campo queda vacío para escribirlo. La app no lee la ubicación:
    solo el nombre de la WiFi.
- **Un certificado autofirmado, en una sola conexión.** Para darle la WiFi del negocio a una Epson
  TM-m30III, la app habla por HTTPS con la página de la impresora, que presenta un certificado firmado
  por ella misma. Solo en esa conexión, abierta por la red propia de la impresora, la app acepta un
  certificado único firmado con su propia clave y solo de la dirección a la que se conectó
  (`PrinterTls.kt`); el resto de la app sigue con la validación del sistema. El análisis de seguridad de
  Play avisa de las implementaciones de `X509TrustManager` y `HostnameVerifier` que lo aceptan todo:
  esta rechaza cualquier otro certificado, pero si Play la marcara, el aviso saldría en Play Console al
  subir la versión que la lleva.
