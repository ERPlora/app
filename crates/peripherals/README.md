# erplora-peripherals

Lógica de hardware POS reutilizable: renderiza **ESC/POS** y lo entrega por el transporte que
nombre el `printer_id`.
Diseño: la tabla de [transportes](#transportes-printer_id) de este README (venía de `ARQUITECTURA.md §2.7`, luego
`architecture/hub/apps/bridge.md` del repo de arquitectura, copiado en
[`docs/legacy/hub/apps/bridge.md`](../../docs/legacy/hub/apps/bridge.md); índice en
[`docs/legacy/README.md`](../../docs/legacy/README.md)). Es el reemplazo en Rust del Bridge Python
(`bridge/ERPlora-Bridge-desktop`), empaquetado como **librería** sin servidor ni UI.

## Consumidores

- **La app de este repo** (`src-tauri/`; antes `apps/tauri` en ERPlora/hub) — **la** app instalable (ADR-0196/0204): sus `invoke` de hardware llaman a este
  crate **in-process**. No hay servidor local, ni puerto, ni token de emparejamiento.

> 🪦 Hubo un segundo consumidor, el **Bridge standalone** (`apps/bridge`, Axum `GET /status` +
> `WS /ws` en `localhost:12321`), al que la web shell llegaba por localhost. ADR-0196 lo retiró y
> **hub#340 lo borró del árbol**: el precio explícito es que una PWA en un navegador, sin la app,
> no imprime tiques térmicos. Historia en `architecture/hub/apps/bridge.md` del repo de arquitectura
> (`erplora-old/architecture`), copiado en
> [`docs/legacy/hub/apps/bridge.md`](../../docs/legacy/hub/apps/bridge.md).

Habla el **mismo protocolo JSON** que la web shell del Hub consume.

## Transportes (`printer_id`)

La decisión original (§2.7) era **red-only**, y su motivo —«un driver por SO no escala»— sigue en
pie. Lo que ha cambiado dos veces es que hay maneras de dar USB y Bluetooth **sin escribir un
driver**, y por ahí han vuelto los dos:

| `printer_id` | Dónde | Transporte | Cola + reintentos |
|---|---|---|---|
| `network:{ip}:{port}` | en todas partes | ESC/POS por TCP al 9100 | **sí** (`queue`: una por impresora) |
| `bluetooth:{mac}` | **solo Android** (ADR-0204, hub#388) | SPP, en el plugin Kotlin | no — fase 1 |
| `usb:{queue}` | **solo escritorio** (hub#1083) | `lp -o raw` a la cola del SO (`usb`) | no — fase 1 |

En los tres el **renderizado es el mismo**: los módulos llaman a `sdk.print` y nunca ven el
transporte. Lo que cambia es por dónde salen los bytes.

- **USB no lleva driver nuestro.** El transporte genérico es la cola RAW del SO (CUPS en macOS y
  Linux); el driver lo escriben Star y Epson, y ESC/POS ya es el lenguaje universal que generamos
  entero. Descartados por reintroducir el problema del driver: `libusb`, WebUSB, OPOS/JavaPOS.
- **La cola de red es una por impresora** (`queue`): los trabajos de una misma dirección, el pulso
  del cajón incluido, salen de uno en uno y en orden, sin mezclar sus bytes, y una impresora apagada
  solo retiene los suyos. Solo se reintenta lo que no llegó a mandarse (no conecta): con una parte del
  trabajo ya en el socket, una conexión que se corta o se queda parada vuelve
  `print_outcome_unknown` y no se repite, porque el papel puede haber salido y repetirlo lo imprime
  dos veces. Un trabajo que nombra la dirección vieja de una impresora que el vigilante encontró por
  su MAC en otra sale por la nueva (`DeviceRegistry::current_target`).
- **Fase 1 = sin cola** para Bluetooth y USB: la política de reintentos de `queue` está escrita
  alrededor de un `connect` TCP. El fallo no se pierde: vuelve
  al llamante y el print host marca el trabajo `failed`. Matiz del USB: el `Ok` de `lp` significa
  que **el spooler aceptó el trabajo**, que es hasta donde ve `lp`; sin papel o con el cable fuera
  el trabajo se queda **retenido en la cola del SO** (con el título `ERPlora`, para reconocerlo
  allí) y `lp` sale 0 igual. Lo que sí vuelve como error es que el spooler lo rechace (cola
  inexistente, deshabilitada o que no acepta trabajos), con la frase de `lp` dentro.
- **El descubrimiento USB pregunta dos veces**: `lpstat -e` (los nombres de destino, que CUPS
  **nunca** traduce) y `lpstat -v` (el URI de cada cola, que dice el cable). La segunda **sí se
  traduce** —«dispositivo para …» en un Mac en español, y macOS elige el idioma por
  `AppleLanguages`, no por `LANG`/`LC_ALL`—, así que cada línea se casa contra los nombres de la
  primera en vez de contra una plantilla por idioma.
- **Windows queda fuera** (spooler RAW: `OpenPrinter`/`StartDocPrinter`/`WritePrinter`) — misma
  idea contra el otro spooler, pero no se puede verificar sin una máquina Windows real: hub#1269.

El escáner por HID lo sigue manejando el SO/navegador como teclado; por eso **no** hay
`scanner`/`keyboard`.

### Validar el USB contra hardware

En CI no hay ninguna impresora enchufada, así que el descubrimiento y la impresión reales se
comprueban a mano en la máquina que tiene el cable (`qa-hub-macos`):

```bash
cargo run -p erplora-peripherals --example usb_queue_probe            # lista, no imprime nada
cargo run -p erplora-peripherals --example usb_queue_probe -- <cola>  # página de prueba REAL
```

## El papel: perfil de la impresora

Los renderizadores escriben el documento una sola vez sobre `EscposBuilder`, que apunta cada paso
(estilo, texto, código de barras, QR, corte); después lo dibuja uno de tres caminos, y
`render_document_with` / `render_test_page_with` dicen cuál tomó (`PaperPath`):

- **Sin perfil** (`Legacy`): el papel de siempre, byte a byte. Lo fija la prueba
  `escpos/tests/legacy_bytes.rs` contra los volcados de `escpos/tests/legacy_bytes/`, que no se
  regeneran.
- **Modo texto** (`Text`): `ESC @`, `FS .` si la codificación es de un byte, `ESC t n` si el perfil
  trae tabla, y el texto en su codificación (`oem_cp` para cp437, cp850, cp852 y cp858; `encoding_rs`
  para Windows-1252; UTF-8 tal cual, sin `FS .`). `FS .` va porque muchas térmicas baratas arrancan, y
  vuelven tras `ESC @`, en el modo chino de dos bytes, donde todo byte desde 0x80 sale como «?» y
  `ESC t` no hace nada. Si falta un carácter en la tabla, el trabajo entero pasa al modo gráfico
  (`GraphicFallback`).
- **Modo gráfico** (`Graphic`): `escpos/graphic/` dibuja el papel en una imagen de un bit del ancho
  del rollo (384 o 576 puntos) con la fuente Noto Sans Mono Medium de `fonts/` (licencia SIL OFL
  1.1 en `fonts/OFL.txt`; unos 390 KB dentro del binario), dibujada con `swash` y ajustada a la
  rejilla de puntos para que cada trazo salga de dos o tres puntos, oscuro y parejo; el QR con
  `qrcode`, y la manda en bandas de 240 puntos con `GS v 0`, `GS ( L` o `ESC *`. El
  código de barras sigue siendo el `GS k` de la impresora.

La hoja de prueba con `encoding_probe` en el documento es el tique de prueba de codificación
(`escpos/probe.rs`), en lugar del de diagnóstico y siempre como texto de la impresora: una línea por
candidata del Hub, cada una con su tabla (`ESC t n`) y «€ á ñ» en su codificación, para elegir en el
papel la tabla que la impresora no sabe decir. Cada línea arranca como un trabajo real en esa
codificación: `FS .` para las de un byte y `ESC @` para UTF-8.

Para ver el papel en modo gráfico sin impresora:
`PAPER_PNG=/tmp/papel.png cargo test -p erplora-peripherals -- --ignored paper_png` escribe el tique
de diagnóstico de 80 mm en un PNG.

## Mapeo Python → Rust (qué portar y de dónde)

| Módulo Rust | Origen Python | Qué hace |
|---|---|---|
| `protocol` | `erplora_bridge/protocol.py`, `Protocol.kt` | Tipos `serde` de `Command`/`Event`/`PrinterInfo`/`Device`. **Elimina** `toggle_keyboard`, evento `barcode`, `keyboard_toggled`. |
| `discovery` | `hardware/discovery.py` (solo rama `network`) | `parse_printer_id`, escaneo de subred /24 al 9100, mDNS (con fabricante, modelo y nombre en la red del anuncio), enriquecido MAC (la que dice la impresora por la difusión de su fabricante, `zywell`, `xprinter` o `hiflying`, o ARP). |
| `usb` | *(nuevo, hub#1083)* | Cola RAW del SO en macOS/Linux: `lp -d <cola> -o raw` y enumeración por `lpstat -v`. Sustituye al `_discover_usb` de `pyusb`, que sí era un driver. |
| `escpos` | `hardware/printer.py` + `_RawNetworkPrinter` (`discovery.py`) | Renderizadores por `document_type` y el papel según el perfil de la impresora (ver [El papel](#el-papel-perfil-de-la-impresora)). |
| `drawer` | `hardware/drawer.py` | Kick ESC/POS pin 2/5, por la cola de la impresora. |
| `queue` | *(nuevo)* | Una cola por impresora de red, con reintento solo de lo que no llegó. En Python la impresión era síncrona. |
| `registry` | `hardware/network.py` + `hardware/watchdog.py` | Registro persistente `devices.json`, MAC vía ARP o la que anuncia la impresora, watchdog de re-localización por DHCP y la dirección de ahora de una impresora que se movió. |

Lo que **no** se porta: `hardware/scanner.py` y `toggle_keyboard`/teclado virtual. El USB
(`pyusb`) y el Bluetooth (`pyserial`) no se portaron tampoco — volvieron por otra vía, sin driver
propio: la cola del SO y el plugin Kotlin.

## Estado

**Implementado**: los módulos (`protocol`, `discovery`, `escpos`, `drawer`, `queue`,
`registry`, `usb`, `lib`) tienen lógica real, no firmas con `todo!()`. `cargo test -p erplora-peripherals`
corre en verde (render ESC/POS contra bytes esperados, los tres caminos del papel, el QR dibujado
leído de vuelta, la cola por impresora contra sockets que se cortan a medias o no contestan, apertura
de cajón, sonda del watchdog, discovery).

> 🪦 Hubo un módulo `printer` con una capa de traits (`Printer`/`CashDrawer`) y **su propia**
> política de reintentos, propuesta en pm#4 y nunca consumida: la app instalable encola por `queue`
> y abre el cajón por `drawer`. **hub#379** lo borró —dos políticas de reintento coexistiendo son
> una que nadie mantiene— y movió sus tests a las vías vivas, que hasta entonces no tenían ninguno.
