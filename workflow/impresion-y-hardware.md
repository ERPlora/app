# WORKFLOW — La aplicación instalada · Impresión y hardware

Prefijo: HUB_APP

## Flujos

### HUB_APP-F13 Buscar impresoras
Estado: parcial — con el permiso de Bluetooth negado o el Bluetooth apagado las impresoras Bluetooth no salen y nada dice por qué (`erplora_discover_printers` de `src-tauri/src/printer_discovery.rs`); en macOS 15 una red local negada se ve como «no hay impresoras»
Actor: administrador, responsable
Pantalla: printing: Impresoras
Pasos:
1. La búsqueda la lanza la lupa «Buscar impresoras» de **Impresión › Impresoras** (PRINTING-F02): no se hace
   sola al abrir la pantalla. «Buscar otra vez» la repite.
2. Antes de buscar, la aplicación le pide a Android lo que le falte de lo que usa la búsqueda (HUB_APP-F07):
   la red local en Android 17 y el Bluetooth desde Android 12, para leer las emparejadas. Con los dos
   concedidos no pregunta nada; un «no» al Bluetooth deja la búsqueda con las de red.
3. La aplicación junta **una sola lista** de cuatro orígenes: la red (mDNS y barrido del 9100), las
   Bluetooth ya emparejadas (solo Android), las colas USB del sistema (solo ordenador) y las apuntadas a
   mano con la orden de HUB_APP-F14 (hoy ninguna pantalla la llama), sin repetir ninguna.
4. Cada una queda en el registro de esta aplicación para poder darle función.
Entra: la red del dispositivo; en Android, la lista de emparejados de Android. El barrido del 9100 recorre
cada red privada IPv4 en la que está el dispositivo (Wi-Fi o cable, por sus propias direcciones) y la de su
salida a internet si la hay, cada una una vez: un local sin internet también se barre (app#17).
Sale: la lista de impresoras (red `network:<ip>:<puerto>`, Bluetooth `bluetooth:<mac>`, USB `usb:<cola>`).
Una de red que se anuncia por mDNS lleva además, si su anuncio los dice, `vendor` y `model` (de las
claves `usb_MFG`, `usb_MDL`, `ty` y `product` de la especificación Bonjour Printing) y `hostname` (su
nombre `<nombre>.local`); los tres son opcionales y no cambian los campos de siempre. Una que solo
contestó al 9100 sale sin ellos y con `category: "unknown"`: una candidata, no una térmica comprobada.
Las Bluetooth salen siempre sin clasificar: se ofrecen las emparejadas cuyo nombre o clase parecen
impresora. Un fallo de Bluetooth o de CUPS **no estropea** la mitad de red, pero tampoco se dice: la lista sale sin ellas.
Si falla: sin permiso de red local la búsqueda **no se hace** y contesta `local_network_permission_denied` en
vez de una lista vacía; con permiso y sin nada, la lista sale vacía (lo dicho en HUB_APP-F09 para macOS). Lo que
dice la pantalla en cada caso, también desde un navegador, está en PRINTING-F02. En el
emulador de Android el barrido recorre la red del emulador y no encuentra nada: no es un defecto (QA).
Implicados: HUB-F196, HUB_PERIPHERALS-F01, HUB_PERIPHERALS-F04, PRINTING-F02, REC_ALTA-F17
QA: qa-hub §8, qa-hub-android Fase 3

### HUB_APP-F14 Añadir una impresora por su IP
Estado: parcial — ninguna pantalla llama a esta orden (`erplora_add_network_printer`): en Impresión › Impresoras, el «+» y «Añadir por su dirección» abren «Nueva impresora» (PRINTING-F03), que guarda la impresora en el negocio sin que la aplicación la pruebe ni la apunte como escrita a mano
Actor: administrador, responsable
Pantalla: printing: Impresoras
Pasos:
1. La pantalla le da a la aplicación la dirección IPv4 de la impresora y su puerto (9100).
2. La aplicación se conecta (3 s de plazo) y **solo si contesta** la guarda.
3. La búsqueda la lista (HUB_APP-F13) y la hoja de prueba sale por ella (HUB_APP-F20).
Entra: `host` y `puerto`. No pide la red local: la pide la búsqueda, al pulsar la lupa «Buscar impresoras»
(HUB_APP-F13).
Sale: la impresora marcada «escrita a mano»: las siguientes búsquedas la siguen listando aunque el barrido
no la vea (otra subred, wifi aislada, mDNS bloqueado).
Si falla: la orden contesta un **código estable** además del texto: `invalid_printer_address` si la dirección
no vale y `printer_unreachable` si la impresora no contestó. Lo que dice la pantalla al añadir una impresora por
su dirección está en PRINTING-F03. Contestar en el 9100 no prueba que sea térmica: una láser de oficina también
contesta.
Implicados: HUB_PERIPHERALS-F02, PRINTING-F03, REC_ALTA-F17
QA: qa-hub-android Fase 3

### HUB_APP-F15 Impresora Bluetooth (solo Android)
Estado: parcial — no hay forma de emparejar desde ERPlora (se empareja en los ajustes de Android); el nombre y la función de una Bluetooth no se vigilan y, apagada, solo se sabe al imprimir
Actor: administrador, responsable, empleado
Pantalla: printing: Impresoras
Pasos:
1. Empareja la impresora en los **ajustes de Bluetooth de Android** (la aplicación no escanea ni empareja,
   para no pedir el permiso de escaneo ni tocar el PIN).
2. En **Impresión › Impresoras** aparece en la lista (HUB_APP-F13) con el nombre del emparejamiento o
   «Bluetooth (MAC)». Dale función y pruébala.
3. Imprimir abre la conexión **en cada trabajo** y la cierra al acabar (no la mantiene).
Entra: el emparejamiento de Android y el permiso de Bluetooth, que pide la búsqueda (HUB_APP-F13).
Sale: los bytes por el canal serie (SPP). A diferencia de la red, **el resultado vuelve de verdad**: la
orden no contesta hasta que los bytes se han escrito o el intento ha fallado.
Si falla: Bluetooth apagado o sin permiso, o impresora fuera de alcance/apagada: la orden rechaza con el
código del motivo (`printer_unreachable` o `bluetooth_permission_denied`; las palabras del sistema van al
registro del dispositivo), la pantalla de Impresión lo dice con una frase en el idioma de quien mira
(PRINTING-F19) y el hub marca el trabajo como fallido para reintentar. El conectar puede tardar segundos; la
orden no deja la pantalla colgada porque corre fuera del hilo principal.
Implicados: HUB_PERIPHERALS-F09, HUB_PERIPHERALS-F14, PRINTING-F02, PRINTING-F05, REC_ALTA-F17
QA: qa-hub-android Pendiente (Bluetooth SPP, fase C; la prueba en una tablet real la sigue ERPlora/app#33)

### HUB_APP-F16 Impresora USB (solo ordenador)
Estado: parcial — una USB se ve, recibe función y se prueba, pero no recibe tiques, comandas, trabajos de la cola ni el cajón al cobrar; en Windows no existe (erplora-old/hub#1269)
Actor: administrador, responsable, empleado
Pantalla: printing: Impresoras
Pasos:
1. En macOS o Linux con la impresora puesta y su controlador instalado, **Impresión › Impresoras**
   la muestra con el nombre de la cola del sistema.
2. Dale función; «Probar» manda la hoja por la cola RAW del sistema.
3. Un tique, una comanda o un trabajo de la cola **no llegan a ella**: la puerta de impresión y el
   alta del puesto solo reconocen impresoras con dirección de red o Bluetooth con MAC
   (`apps/web/src/lib/print.ts:199-202`); una USB entra en el registro con dirección vacía
   (`crates/peripherals/src/registry.rs:155-168`).
4. En Android no hay cola del sistema: un identificador `usb:` falla con `printer_unreachable` (en el
   registro: «… usa una de red o una Bluetooth emparejada»).
Entra: el identificador `usb:<cola>`.
Sale: solo la hoja de prueba y la orden directa; con las colas CUPS la aplicación comprueba el estado
antes de enviar y cancela a los 15 s lo que no sale (`HUB_PERIPHERALS-F07`).
Si falla: en Windows no se listan colas (no hay `lp`): una impresora USB de Windows se usa por red.
Implicados: HUB_PERIPHERALS-F03, PRINTING-F02, REC_ALTA-F17
QA: qa-hub §8

### HUB_APP-F17 Dar nombre y función a una impresora, y quitarla
Estado: parcial — un nombre puesto a mano lo pisa la siguiente búsqueda; quitar la función o borrar la impresora aquí no da de baja al dispositivo en el hub; no hay ninguna pantalla que llame a renombrar ni a quitar
Actor: administrador, responsable, empleado
Pantalla: printing: Impresoras
Pasos:
1. En la tarjeta de la impresora elige una función en el desplegable «Rol» (Recibo, Cocina, Barra,
   Etiqueta): la aplicación la guarda en el registro del dispositivo (`devices.json`, en su carpeta de
   datos) y devuelve el registro entero.
2. La orden de **renombrar** cambia el nombre y la de **quitar** borra la entrada; ambas devuelven el
   registro actualizado.
3. En el siguiente arranque, si el dispositivo tiene una única impresora **de red** (con dirección) y ninguna
   función en todo el registro, la página le pone «Recibo» sola (`print-host.ts:66-68`); una Bluetooth o una USB
   sola no la recibe.
Entra: la clave de la impresora (MAC o identificador) y el valor; la función `receipt`, `kitchen`, `bar` o
`label`.
Sale: el registro de **este dispositivo**; el hub lo sabe solo cuando el puesto se da de alta (HUB_APP-F18).
Si falla: una impresora que el registro no tiene («escanea otra vez»). **Un nombre puesto a mano lo
sobrescribe la siguiente búsqueda** del mismo equipo (`crates/peripherals/src/registry.rs:199-212`,
`existing.name = name`). Quitar la entrada del registro no retira al dispositivo del hub ni la función
queda sin dar de baja: el dispositivo se vuelve a dar de alta solo mientras tenga otra función, y una
función ya anunciada no se retira (`HUB-F197`). No existe la acción «dejar sin función». La orden de
renombrar y la de quitar existen y están concedidas, pero **ninguna pantalla las llama** (el SDK no tiene
`setDeviceName` ni `removeDevice`; el módulo Impresión solo usa `setDeviceRole`, `addNetworkPrinter` y
`testPrint`) y, con una clave que no existe, contestan «correcto» (`registry.rs:326-328,371-373`).
Implicados: HUB-F196, HUB-F197, HUB_PERIPHERALS-F04, PRINTING-F04
QA: qa-hub §8

### HUB_APP-F18 Ser el puesto que imprime
Estado: parcial — el puesto solo imprime mientras la ventana está viva (no hay icono de bandeja ni nada que la mantenga al cerrarla) y, en Android, mientras el sistema no la congele (la pantalla sigue encendida con la aplicación abierta, HUB_APP-F02; con la pantalla apagada o en segundo plano, Android la congela: HUB_APP-F26); una función quitada en el hub no la retira este puesto
Actor: sistema
Pantalla: ninguna
Pasos:
1. Al abrir el hub dentro de la aplicación, la página pregunta a la aplicación si hay hardware
   (`erplora_bridge_status`: contesta con la versión de la aplicación, la de `tauri.conf.json`).
2. Si lo hay, la página lee el registro de impresoras de la aplicación y, si hay una sola impresora
   **de red** y ninguna función, le pone «Recibo» (una Bluetooth sola no la recibe, `print-host.ts:66-68`).
3. La página da de alta este equipo en el hub como puesto de las funciones de sus impresoras alcanzables
   y abre el canal en vivo de la cola; cada trabajo que el hub le entrega se lo pasa a la aplicación
   (HUB_APP-F19).
4. Si la ventana se cierra, el canal se cae con ella; el hub da el puesto por muerto a los 90 s.
Entra: el registro de la aplicación y la sesión del hub.
Sale: la aplicación aporta la lista, la versión y la orden de imprimir; la cola, las funciones y la
reconexión son del hub y de la página.
Si falla: un navegador sin aplicación no es puesto. Una USB no cuenta como alcanzable (HUB_APP-F16). Lo
que la aplicación no hace es avisar al hub de que una impresora se apagó: el vigilante marca en línea o fuera de
línea cada 30 s en `devices.json` y sus eventos van a un `eprintln!` que nadie lee (HUB_PERIPHERALS-F05).
Implicados: HUB-F196, HUB-F197, HUB-F198, HUB_PERIPHERALS-F04, HUB_SHELL-F73, HUB_SHELL-F74, HUB_SHELL-F162, REC_ALTA-F17
QA: qa-hub §8

### HUB_APP-F19 Imprimir un tique, una factura o una comanda
Estado: parcial — desde hub#2494 la impresora de red contesta lo que pasó con el papel, pero una impresora encendida sin papel o con la tapa abierta sigue contestando «correcto» (no se consulta su estado), la cola interna vive en memoria y su trabajador único retiene ~13 s a las demás impresoras del equipo por cada trabajo a una apagada
Actor: sistema, empleado
Pantalla: ninguna
Pasos:
1. Una venta cobrada, una comanda disparada o un trabajo de la cola llegan a la aplicación con la
   impresora de su función, el tipo de documento y el documento estructurado.
2. La aplicación comprueba el identificador, que el tipo es uno de los ocho conocidos, el perfil de la
   impresora si llega y que el documento se puede componer; si no, **rechaza ya** y el error vuelve a
   quien pidió el papel. Cómo compone depende del perfil (HUB_PERIPHERALS-F16):
   - **Sin perfil** (un Hub o una web anteriores al perfil), el papel de siempre, byte a byte: 32
     columnas, juego cp437, el euro como «EUR» y una letra con tilde que cp437 no tiene sin la tilde
     (Á → A, Õ → O); las que tiene (á, é, í, ó, ú, ñ, Ñ, É, Ü) salen con ella.
   - **Con perfil en modo texto**, al ancho del rollo (32 columnas en 58 mm, 48 en 80 mm), con la
     codificación y la tabla del perfil y el euro de verdad si la tabla lo tiene. Con una tabla de un
     byte, antes de elegirla saca a la impresora del modo chino de dos bytes (`FS .`), en el que
     arrancan muchas térmicas baratas y en el que el euro y las tildes salen como «?». Si el trabajo
     lleva un carácter que la tabla no tiene, sale entero como imagen en vez de con un «?».
   - **Con perfil en modo gráfico**, como una imagen del ancho del rollo dibujada por la aplicación,
     con todos los caracteres.
3. **Red**: espera su turno en la cola de esa impresora y **espera** a que salgan (`erplora_print` →
   `print_to_network`, hub#2494); los trabajos de otra impresora no esperan. Si el vigilante encontró la
   impresora por su MAC en otra IP, sale por la nueva aunque el hub nombre la vieja. 3 s para conectar,
   10 s para escribir. Contesta «correcto» cuando la impresora se queda los bytes (y cierra la
   conexión). Solo reintenta si no mandó nada: 3 intentos, 2 s entre uno y otro. Si ya mandó una parte
   y la conexión se corta, no la repite.
4. **Bluetooth**: manda los bytes por el canal serie y contesta cuando se han escrito; el fallo vuelve.
5. **USB**: la orden existe pero la puerta no se la da (HUB_APP-F16).
Entra: el identificador de la impresora, el tipo de documento, el documento (nunca HTML) y,
   opcionalmente, el perfil de la impresora (`profile`: ancho de papel, modo, comando gráfico,
   codificación, tabla y corte automático). Un perfil con un valor desconocido se rechaza con
   `invalid_payload`; un campo que la aplicación no conoce se ignora.
   En la comanda (`kitchen_order`), bajo el número y en este orden: la marca de urgencia (el texto de
   `priority` tal como llega del Hub; `HIGH`, la palabra del contrato anterior, sale como «!! URGENTE !!»
   en el idioma del papel), la de alergia (el texto de `allergy`) y la de copia («DUPLICADO», la misma
   del tique) solo con `duplicate: true`. Sin esos campos, o vacíos, la comanda sale como siempre.
   Cada plato sale con su cantidad y su nombre: «2x Croquetas» si es por unidades y, si el Hub manda la
   unidad de un plato al peso (`unit`), con ella en lugar de la «x»: «0,35 kg Gambas al peso» (en el vale
   de anulación, con su signo: «-0,35 kg»). Sin `unit`, el plato sale como siempre.
   En el tique, la factura y la cuenta, cada línea sale igual: «2x Café» por unidades y, con `unit`, «0,35 kg
   Gambas». Si el Hub manda además el precio de una línea al peso (`unit_price`, por la cantidad que dice
   `price_per`: «kg», «100 g»), la línea dice su nombre con su importe y, debajo, cuánto y a qué precio, como
   el tique de la pantalla: «0,5 kg x 32,00 € / kg».
   Debajo de la línea van, en este orden, los platos de su menú (`components`), sus opciones (`modifiers`) y
   su nota (`notes`, «> Alergia a los frutos secos»): la nota sale siempre, lleve o no la línea platos u
   opciones, y una larga se parte por palabras y sigue sangrada. En la comanda, igual, con «>>».
   En el tique, bajo el subtotal sale una línea por tipo de IVA con su cuota («IVA 10% 5,48»), como en la
   pantalla, si el Hub manda el desglose por tipo (`tax_breakdown`); sin él, una sola línea con la cuota total
   («IVA 5,48»). La factura completa lleva además su tabla de tipo, base y cuota.
   Los importes, las cantidades y el tipo de IVA que escribe la aplicación llevan el separador decimal del
   idioma del papel (`locale`), como la pantalla del negocio: «TOTAL 10,00» y «0,35 kg» en español,
   «TOTAL 10.00» y «0.35 kg» en inglés; sin `locale`, el papel español. Lo que el productor manda ya
   escrito como texto (la cantidad de la factura, la etiqueta de un tipo) sale tal cual.
   Si el documento trae el símbolo de la moneda (`currency_symbol`, de uno a cinco caracteres), cada
   importe del tique, la factura, la cuenta, el informe de caja y la etiqueta lo lleva como lo escribe ese
   idioma: «TOTAL 26,50 €» en español, «TOTAL €26.50» en inglés y «CHF 26.50» si el símbolo acaba en
   letra; sin él, o con uno que no vale, el importe sale como antes, sin símbolo.
   La fecha del tique, la factura, la cuenta y el informe de caja (`date`, «21/11/2026 15:41») y la hora de
   la comanda (`time`, «17:06») son las que manda el Hub, ya en el reloj del negocio, y salen tal cual: un
   tique reimpreso lleva la hora del cobro y una comanda reimpresa la del envío de la ronda. Sin el campo, o
   vacío, sale la hora del dispositivo.
Sale: lo que **se le devuelve a la pantalla** por caso:

   | Caso | Qué recibe quien pidió el papel |
   |---|---|
   | Identificador mal formado, tipo desconocido, perfil con un valor desconocido, documento que no compone | Error al instante: `invalid_printer_address`, `unknown_document_type`, `invalid_payload` |
   | Red, impresora apagada, IP equivocada, sin permiso de red local en Android 17 o en macOS 15 | Error `printer_unreachable` tras los 3 intentos (unos 13 s) (hub#2494): no le llegó ni un byte, se puede reintentar; el motivo del sistema («Connection refused», «timed out»…) solo en el registro |
   | Red, la conexión se corta o se queda parada con parte del tique ya mandada (atasco, apagón a medias) | Error `print_outcome_unknown` al instante, sin reintento: el papel puede haber salido entero, a medias o nada, y decide una persona |
   | Red, impresora encendida pero sin papel o con la tapa abierta | **«Correcto» y nada más**: no se consulta el estado de la impresora; escribir en el socket funciona |
   | Bluetooth fuera de alcance o apagado; sin permiso | Error `printer_unreachable`; `bluetooth_permission_denied` |
   | USB (solo la hoja de prueba) | Error con el motivo si la cola no está lista o no saca el trabajo en 15 s |

   Quien lo pidió trata el «correcto» como entregado y el error como no impreso: la puerta directa de
   la caja devuelve `printerFailed` y la caja avisa con «Reintentar» (HUB_SHELL-F70, F72, F78); el
   puesto que vacía la cola del hub manda `done` o `failed` según la respuesta (HUB-F199).
   Lo que espera turno vive en memoria: se pierde al cerrar la aplicación; no se deduplica el `jobId`.
Si falla: lo anterior. Sin papel o con la tapa abierta la respuesta sigue siendo «correcto»: ahí la
salida de verdad es mirar el papel (qa-hub §8: «mira si sale papel, no el valor de retorno»). Ver
también `HUB_PERIPHERALS-F06` y `HUB-F199`.
Implicados: HUB-F199, HUB_PERIPHERALS-F06, KITCHEN-F08, PRINTING-F07, PRINTING-F10, SALES-F01
QA: qa-hub §8, qa-hub-restaurant §16, qa-hub-android Fase 3

### HUB_APP-F20 Hacer una hoja de prueba
Estado: hecho
Actor: administrador, responsable, empleado
Pantalla: printing: Impresoras
Pasos:
1. Pulsa «Probar» en la tarjeta de la impresora (o se envía sola al añadir por IP).
2. La aplicación compone la hoja (idioma y nombre del negocio, si llegan; si no, «ERPlora» en español) y
   la manda: por la cola interna si es de red, directa si es USB o Bluetooth. Con el perfil de la
   impresora, la hoja es el **tique de diagnóstico** (HUB_PERIPHERALS-F14): símbolos de moneda, letras
   del español y del rumano, tamaños, importes alineados, una regla del ancho, un QR, un código de barras
   y el perfil escrito; nunca abre el cajón, y corta solo si el perfil tiene el corte automático. Las dos
   hojas dicen la impresora y el perfil con las palabras de la pantalla de la impresora del Hub
   («Conexión: Red», «Modo de impresión: Gráfico») y la fecha como el resto del papel («20/12/2026 13:19»).
3. Si el Hub manda la lista de candidatas de codificación (`encoding_probe`), la hoja es en su lugar el
   **tique de prueba de codificación** (HUB_PERIPHERALS-F14), haya perfil o no: una línea por
   candidata, con su letra en grande y «€ á ñ» en su tabla, y en la pantalla las mismas letras, para
   elegir en el papel la que sale bien, porque la impresora no dice qué tabla tiene.
Entra: el identificador de la impresora y, opcionalmente, el nombre del negocio, el idioma, el perfil
de la impresora y la lista de candidatas de codificación (hasta 12).
Sale: la hoja; nada guardado; no pasa por la cola del hub. Un módulo más antiguo que la aplicación
no manda datos y la hoja sale igual con «ERPlora» en español.
Si falla: de red, tras los intentos (unos 13 s) vuelve `printer_unreachable` (HUB_APP-F19,
hub#2494). De USB o Bluetooth, el error vuelve en el momento. En los dos casos sale en rojo en la
pantalla de Impresión, dicho en el idioma de quien mira («La impresora no contesta. Comprueba que está
encendida y conectada.», PRINTING-F19).
Implicados: HUB_PERIPHERALS-F14, PRINTING-F05
QA: qa-hub §8, qa-hub-android Fase 3

### HUB_APP-F21 Abrir el cajón
Estado: parcial — el cajón se abre por la impresora, pero no sin venta, una USB nunca lo recibe y el error se descarta antes de llegar a la persona
Actor: sistema, empleado
Pantalla: ninguna
Pasos:
1. Con «Abrir cajón al cobrar» activo, el dispositivo que cobró le manda a la aplicación el pulso para la
   impresora de Recibo.
2. **Red**: manda cinco bytes por la cola de esa impresora (HUB_APP-F19), con sus plazos y sus
   reintentos: nunca caen en medio de un tique que se está imprimiendo; **Bluetooth**: por
   el canal serie, esperando el resultado; **USB**: la orden existe pero la puerta no se la da al cobrar.
3. El pulso va por el pin 2; la orden trata cualquier otro valor como pin 5, pero ninguna pantalla manda otro
   (el SDK pone 2 y `print-on-sale.ts:195` no lo pasa): el pin 5 no se puede elegir.
Entra: la impresora y el pin.
Sale: el pulso; nada guardado ni avisado al hub.
Si falla: la orden **sí devuelve el error** (a diferencia de imprimir): conexión rechazada, impresora
inalcanzable. Pero la pantalla lo descarta (`apps/web/src/lib/print-on-sale.ts:195`, `.catch(() =>
undefined)`). Una IP que no responde devuelve `printer_unreachable` tras los intentos de la cola. Un
pulso por el pin equivocado no da error: el cajón no se abre.
Implicados: HUB-F207, HUB_PERIPHERALS-F15, PRINTING-F13, SALES-F01
QA: qa-hub §8, qa-hub-restaurant §16

### HUB_APP-F22 Imprimir un documento A4 con el diálogo del sistema
Estado: hecho
Actor: empleado, administrador, responsable
Pantalla: Ventana de impresión
Pasos:
1. Desde un documento A4 que **manda su HTML** a la puerta de impresión, la persona pulsa imprimir. La ficha
   de factura lo manda cuando la factura no sale por una impresora del sistema de Impresión (INVOICE-F18).
2. **Ordenador**: se abre una ventana que enseña el documento y, al cargar, el diálogo de impresión del
   sistema con su lista de impresoras y «Guardar como PDF»; la ventana se queda detrás como vista previa
   hasta que se cierra.
3. **Android**: se abre la pantalla de impresión de Android con el documento a A4, con el margen que pide
   la página (`@page { margin: … }`) o, si no pide ninguno, 1 cm por lado, el que deja un navegador;
   también al guardarlo con «Guardar como PDF», que por sí solo imprimiría hasta el borde del papel.
Entra: el HTML del documento (no vacío, con tope de tamaño).
Sale: nada guardado. Se contesta cuando el diálogo se ha pedido; lo que la persona haga en él (imprimir,
guardar, cancelar) es del sistema.
Si falla: documento vacío o demasiado grande: `print_document_refused`; sistema sin diálogo (iOS):
`native_print_unsupported`; ventana que no se abre: `native_print_failed`. Si el diálogo falla y
hay una impresora de «Recibo» alcanzable, **la puerta sigue**: el documento sale por la térmica y vuelve
`via: bridge`, dado por impreso (`print.ts:375-411`); solo sin impresora devuelve el motivo. El documento corre sin scripts (política
que no permite ninguno), sin permisos de ninguna orden y sin poder navegar a otro sitio.
Implicados: HUB_SHELL-F77, INVOICE-F18
QA: qa-hub-android Fase 3

### HUB_APP-F23 Leer una tarjeta NFC para entrar
Estado: parcial — la lectura con tarjeta y tableta reales no está validada (ERPlora/app#33, que sustituye a erplora-old/pm#145); en ordenador no existe y el lector USB sigue siendo la vía
Actor: responsable, empleado
Pantalla: HUB_SHELL: Acceso
Pasos:
1. En Android, en una pantalla que espera una tarjeta (acceso con placa, aprobación, ficha de personal),
   la persona acerca la tarjeta a la tableta.
2. La página abre una ventana de lectura de 15 s (acotada entre 1 y 60 s) y la repite mientras alguien
   la espera; la tableta pita al leer.
3. La aplicación contesta el número de la tarjeta (el UID en mayúsculas hexadecimal, sin separadores),
   que entra por **la misma puerta** que el lector USB: ninguna pantalla sabe de dónde vino.
Entra: la tarjeta (se leen NFC-A, B, F y V; no se busca mensaje).
Sale: la placa, que viaja en claro a la página y de la página al hub; el hub guarda un índice HMAC-SHA256 y un
hash argon2, nunca el número (`identity.rs:240-251`); nada guardado aquí.
Si falla: tres rechazos distintos: sin lector (`nfc_unavailable`: la página deja de preguntar toda la
sesión), lector apagado (`nfc_disabled`: «El NFC está apagado en este aparato. Enciéndelo para leer las
tarjetas acercándolas.», una vez por pantalla) y tarjeta que da un número nuevo en cada lectura
(`nfc_random_uid`: «Esta tarjeta da un número distinto cada vez que se lee, así que no puede usarse como
placa. Prueba con otra.»). Un UID de ceros o de menos de 4 bytes también se rechaza. Pasada la ventana sin
tarjeta no es un error. En ordenador la orden contesta siempre `nfc_unavailable`. El NFC no es requisito
de instalación: la ficha de Play sigue abierta a tabletas sin chip.
Implicados: HUB-F134, HUB_SHELL-F05, HUB_SHELL-F87
QA: ninguno

### HUB_APP-F33 Leer en voz alta las respuestas del asistente con la voz del sistema (Android)
Estado: no hecho — retirado: ERPlora no tiene voz propia. El asistente no lee sus respuestas en voz alta ni se le dicta; para hablar, la persona usa el micrófono del teclado del dispositivo, que escribe en la caja del asistente como en cualquier campo (BASE-F93 de `ERPlora/hub`)
Actor: responsable, empleado
Pantalla: HUB_SHELL: Asistente
Pasos:
1. La aplicación no lleva las órdenes de la voz del sistema (`tts_available`, `tts_speak` y `tts_stop`)
   ni la consulta del motor de texto a voz de Android en el manifiesto.
2. Una versión anterior ya instalada conserva esas órdenes hasta que se actualiza, pero ninguna página
   las llama.
Entra: nada.
Sale: nada; la aplicación no reproduce las respuestas en voz alta.
Si falla: una página que pida una de esas órdenes recibe el rechazo de Tauri («Command not found») y sigue
sin ella.
Implicados: BASE-F93 (ERPlora/hub)
QA: ninguno — no hay comportamiento propio que probar

### HUB_APP-F34 Poner en automático una impresora de red recién sacada de la caja
Estado: hecho
Actor: administrador, responsable
Pantalla: printing: Impresoras (solo en la aplicación instalada)
Pasos:
1. La persona enchufa al router la impresora nueva, que sale de fábrica con una dirección fija (la Iggual,
   `192.168.1.100`; la Xprinter, `192.168.123.100`) que casi nunca es la de la red del local.
2. En **Impresión › Impresoras** pulsa «Configurar mi impresora de red» y elige la marca entre las que
   la aplicación sabe configurar (`erplora_printer_setup_brands`; de cable, Iggual y Xprinter). Cada marca
   es un módulo con su búsqueda y su paso a automático, sobre el mismo intercambio: una pregunta por
   difusión, una respuesta con los ajustes de red de la impresora (MAC, dirección, máscara, puerta, puerto
   y la marca de automático, en el mismo orden en las dos) y una orden que guarda ajustes nuevos.
3. La aplicación pregunta con el protocolo del fabricante por la difusión general, `255.255.255.255`
   (`erplora_find_printers_to_set_up`): la Iggual con `ZY0001FIND` al UDP 1460 y la Xprinter con
   `XP0001FIND` al UDP 9000. En su dirección de fábrica la impresora contesta aunque esté en otra red, y a
   la difusión de la red del local no contesta. Enseña las que contestan, cada una con su MAC, su
   dirección y si ya está en automático, y la persona elige la suya (la nueva es la que tiene la dirección
   fija).
4. `erplora_set_up_network_printer` le pide que tome la dirección del router: a la Iggual le devuelve sus
   propios ajustes con el automático activado (`ZY0001SAVE`); a la Xprinter, la orden de su fabricante
   (`XP0001SAVE`) con su MAC, su dirección, su máscara y su puerta de siempre, el puerto 9100 y el
   automático activado. La impresora los guarda y se reinicia.
5. Unos 8 s después (la Iggual medida) vuelve con la dirección que le da el router; la aplicación la
   espera, la deja añadida en el registro por su MAC con su dirección nueva y la contesta como la
   búsqueda de impresoras (`network:<dirección>:9100`, de nombre «Iggual (<dirección>)» o «Xprinter
   (<dirección>)»), lista para darle su función (HUB_APP-F17). Si el registro ya la tenía por su MAC o
   por esa dirección, conserva su función.
Entra: la marca y la MAC de la impresora que contestó.
Sale: la impresora en automático, añadida con su MAC y su dirección nueva. Una que ya estaba en
automático no se toca: guardar la reiniciaría; se añade tal cual.
Si falla: si no contesta ninguna impresora de la marca, la búsqueda devuelve una lista vacía y la pantalla
lo dice. Sin el permiso de red local de Android, la búsqueda contesta `local_network_permission_denied`. Si
no contesta ninguna impresora con esa MAC, o si se reinicia y no vuelve en automático en 30 s (un router
que no da direcciones, un firmware que no acepta el automático), la orden contesta `printer_unreachable`;
si la pregunta no puede salir del aparato, `io_error`. Entonces queda el camino de siempre: la hoja de
configuración que imprime el botón de la impresora y el paso a automático de su manual. Si la WiFi del aparato deja
de entregar lo que llega por difusión, la búsqueda sale vacía aunque la impresora esté en el router: la Iggual
contesta siempre a `255.255.255.255`, también a una pregunta dirigida a su dirección (y lo mismo hace una Iggual
WiFi con la pregunta de Xprinter), así que la aplicación no tiene otra forma de oírla. Se ha visto dos veces en la
misma tableta Lenovo (TB361FU): con Android 16, tras día y medio conectada, y con Android 17. No le llegaba ninguna
trama de difusión, tampoco las peticiones ARP, mientras lo dirigido y el multicast sí llegaban y Android la dejaba
pasar (el bloqueo de multicast cogido y el filtro de paquetes que Android le pone a la WiFi sin tirarla), y las dos
veces apagar y encender la WiFi de la tableta lo arregló. Medido con la Iggual de 80 mm (módulo `ZY80-Q1`):
tras guardar sigue contestando ~1,5 s con los ajustes nuevos en su dirección vieja y luego calla ~5,5 s
mientras se reinicia, así que solo cuenta la respuesta de después; su página del puerto 80 se queda
colgada con una conexión que no manda petición hasta que se reinicia, y la aplicación no la usa.
Probado en la tableta Android (Lenovo, Android 16), llamado desde una página enlazada como la pantalla del Hub: con la
impresora en `192.168.1.100` fija, la búsqueda la encontró en 1,5 s y la configuración la devolvió en automático en
`192.168.100.174` en 7,7 s, añadida en el registro por su MAC. Con Android 17 (la misma tableta, 01/01), la
búsqueda encontró en 1,5 s la Iggual de cable y, con la pregunta de Xprinter, una Iggual WiFi que también la
contesta; no se configuró ninguna.
La Xprinter está programada con lo que publica su fabricante, sin probarla con una impresora: la pregunta, la
respuesta y la orden de guardar, como las escribe y las lee su SDK de Android (`PosUdpNet` y `UdpDevice` de
`printer-lib` 3.5.8; su manual documenta esas dos operaciones, sin los bytes), y su dirección de fábrica, de su guía
de configuración de red. Lo que su fabricante no dice se toma de la Iggual: que se reinicia al guardar (callando un momento antes de
volver) y los 30 s de espera. Con una unidad delante queda por comprobar que vuelve así, en automático, y que
imprime por el 9100.
Implicados: HUB_APP-F13, HUB_APP-F14, HUB_APP-F17, PRINTING-F25 (ERPlora/hub)
QA: printing-setup (recorrido del Hub)

### HUB_APP-F36 Poner en marcha una impresora WiFi recién sacada de la caja (Android)
Estado: parcial — los pasos 1 a 7 están en la aplicación, también el camino a mano de PRINTING-F27 con los datos de
la impresora (hub#3590). Probado con la impresora en una tableta con Android 17 y la aplicación de la versión 1.1.44:
el camino automático con la impresora emitiendo su red de fábrica, como la dejan los pasos del botón, rechazar el
diálogo de Android y repetir, el camino a mano con una red de la impresora de otro nombre y con clave, la impresora
que el negocio ya tenía, y que la impresora guarda tal cual una clave con espacio, `&`, `=`, `+`, `%`, `#`, `!` y
`?`. Quedan por probar con una impresora delante una clave de WiFi equivocada, que la deja sin red hasta repetir los
pasos del botón; que la dirección que reparte su red sea la de la impresora también en otras unidades; y una impresora
de otra familia (app#123)
Actor: administrador, responsable
Pantalla: printing: Impresoras (solo en la aplicación instalada en Android 10 o superior)
Pasos:
1. Lo que ve la persona, sus textos y sus avisos (también los pasos del botón para que la impresora emita su red)
   están en PRINTING-F27 del Hub. Aquí, lo que hace la aplicación por debajo, comprobado con una iggual TP EASY 80
   WiFi (versión `3.003PR6M`, módulo `WF-B30D` 1.2.7).
2. `erplora_printer_setup_brands` ofrece, solo en Android 10 o superior, una marca más, «Iggual WiFi», con su propio
   módulo: esta impresora no contesta a la búsqueda de las Iggual de cable (`ZY0001FIND`, UDP 1460) y su camino es
   otro. La orden que la configura recibe la red y la clave de la WiFi del negocio; la clave no se guarda en el
   registro ni se escribe en los logs.
3. La aplicación trabaja con la impresora en modo punto de acceso, en el que emite la red `Printer`, abierta, en
   2,4 GHz; ella es `10.10.100.254` y da dirección (`10.10.100.x`) a quien se une. La aplicación se une a esa red sin salir de ella
   con `WifiNetworkSpecifier` y `ConnectivityManager.requestNetwork` (permiso `CHANGE_NETWORK_STATE`; el sistema
   enseña su diálogo para aceptar la conexión) y ata sus sockets a la red concedida. Espera hasta un minuto a que
   aparezca `Printer`, lo que tarda en salir tras pasarla a AP con el botón, antes de darla por no encontrada.
4. Por esa red, la aplicación envía a la página del puerto 80 de `10.10.100.254`, con autenticación básica
   `admin` / `admin`, `POST save_action.html` con `wifi_ssid` (la red del negocio), `wifi_key` (su clave; el
   formulario admite de 8 a 64 caracteres), `EncType=WPA2PSK`, `EncAlgorithm=AES` y `setting_dhcp=DHCP`. La impresora
   contesta 200 y lo guarda, pero no cambia de red hasta reiniciarse.
5. La reinicia por UDP en el puerto 48899 de `10.10.100.254`: `HF-A11ASSISTHREAD` (contesta
   `<dirección>,<MAC>,WF-B30D`), `+ok` y `AT+Z`. A `AT+Z` no le exige respuesta: en la tableta su `+ok` no llega
   aunque la impresora se reinicie. Después suelta la red y Android devuelve la tableta a la WiFi del negocio. Nadie
   toca la impresora.
6. Tras reiniciarse, la impresora deja de emitir `Printer` y entra en la WiFi del negocio (también en 5 GHz) con la
   dirección que le da el router; en la prueba, a los 20-40 s. No contesta al puerto 1460: la aplicación la busca por
   difusión de `HF-A11ASSISTHREAD` al 48899 de la red del negocio, que devuelve `<dirección>,<MAC>,WF-B30D`, sin
   barrido. La deja en el registro por su MAC con su dirección, como HUB_APP-F34, y la devuelve como la búsqueda
   (`network:<dirección>:9100`, de nombre «Iggual WiFi (<dirección>)»), lista para darle su función (HUB_APP-F17).
   Imprime por el 9100.
7. Para el camino a mano de PRINTING-F27, la orden que la configura (`erplora_set_up_wifi_printer`) acepta además el
   argumento opcional `printer: { ssid, password, address }`, con los tres campos opcionales (uno vacío cuenta como no
   dado): el nombre de la red de la impresora, su clave y la dirección de la impresora. Sin nombre, se une a una red
   abierta cuyo nombre empieza por `Printer`; sin dirección, habla con la que reparte las direcciones en la red a la
   que se ha unido (es la impresora) o, si no la sabe, con su puerta de enlace. Con esos datos se une a esa red y habla
   con esa dirección en lugar de `Printer` y `10.10.100.254`; lo que le envía y cómo la reinicia no cambian.
Entra: la red de la tableta y la clave que escribe la persona, que solo pasa de camino a la impresora; en el camino a
mano, además, el nombre y la clave de la red de la impresora y su dirección, si la persona los da.
Sale: la impresora en la WiFi del negocio, en automático, añadida en el registro por su MAC con su dirección nueva;
la tableta, de vuelta en su WiFi.
Si falla: la aplicación distingue, para que la página dé su aviso, que no consigue la red `Printer` (el sistema no la
encuentra, lo normal con una impresora tal como sale de la caja, o la persona rechaza el diálogo: `requestNetwork`
acaba en `onUnavailable`), que la consigue pero la página del puerto 80 o el saludo del 48899 no contestan, y que
tras el reinicio no aparece en la WiFi del negocio (clave equivocada o red que no admite WPA2: la impresora no ofrece
WPA3); en este último caso la impresora ya busca la WiFi del negocio y no emite `Printer`, así que al repetir hay que
volver a pasarla a AP con el botón. Si el reinicio no llega, la impresora sigue emitiendo `Printer` y también acaba
en que no aparece; volver a pulsar «Configurar» lo repite todo. Cuando la aplicación deja de esperar la red
`Printer`, Android enseña encima su propio aviso, en el idioma del sistema («Something came up…», con «OK»), que la
persona cierra. Sin el permiso de ubicación Android no da el nombre de la red de la tableta, y «Red WiFi» sale vacía
para escribirla. Una impresora a la que llega pero que no contesta a la página de configuración
de esta familia ni a su protocolo del 48899 se rechaza con `printer_not_supported`, para que la página diga que no
es de las que la aplicación sabe configurar. Sin el permiso de red local de Android, contesta
`local_network_permission_denied`, como la búsqueda. En un ordenador y en un Android anterior al 10 la marca no se
ofrece.
Cómo llega la impresora y su menú: tal como sale de la caja suele estar en modo cliente (STA), sin emitir red,
buscando la WiFi `Printer004` con la dirección fija `192.168.123.101`; entonces la aplicación no encuentra `Printer` y
la página enseña los pasos del botón. El menú del botón sale al encenderla con FEED pulsado y se recorre con
pulsaciones cortas, con un tiempo de espera de 10 s: la opción 1, modo WiFi AP/STA, abre 1 AP, 2 STA y 3 volver; la
opción 5 devuelve la configuración de fábrica. Elegir AP la deja emitiendo `Printer` sin apagarla ni encenderla (la
hoja que imprime sola dice `Run mode: AP` y `SSID: Printer`), y su red tarda hasta un minuto en aparecer.
Implicados: HUB_APP-F13, HUB_APP-F17, HUB_APP-F34, PRINTING-F27 (ERPlora/hub)
QA: ninguno todavía

### HUB_APP-F37 Poner en marcha una Epson TM-m30III WiFi recién sacada de la caja (Android)
Estado: parcial — programado con la documentación de Epson, sin probarlo con una impresora; la ventana del Hub ya pide
la clave de la impresora (PRINTING-F28)
Actor: administrador, responsable
Pantalla: printing: Impresoras (solo en la aplicación instalada en Android 10 o superior)
Pasos:
1. `erplora_printer_setup_brands` ofrece, solo en Android 10 o superior, la marca «Epson WiFi» (`epson_wifi`), con
   `wifi: true` y `needs_printer_password: true`: la pantalla pide la red y la clave de la WiFi del negocio y además la
   clave de la impresora, la de su etiqueta (sin etiqueta, su número de serie, de 10 caracteres, con mayúsculas y
   minúsculas), que la orden recibe en `printer.password`. Sin ella contesta `invalid_payload` sin unirse a nada.
2. Encendida sin cable USB ni de red, sin WiFi configurada y sin haberse emparejado nunca por Bluetooth, la impresora
   arranca en SimpleAP: emite su propia red, `DIRECT-TM-m30III-<número de serie>`, e imprime la hoja «SimpleAP Start».
   Si no arranca sola, se pone en SimpleAP desde su menú (los pasos del botón Feed están en su guía técnica).
3. Antes de salir de la WiFi del negocio, la aplicación barre el 9100 de sus redes (como la búsqueda de impresoras) y
   apunta lo que ya contesta.
4. Se une a la red de la impresora con `WifiNetworkSpecifier`, cualquier red cuyo nombre empiece por
   `DIRECT-TM-m30III-` (o la que se dé en `printer.ssid`), como WPA2 con la clave de la impresora, y habla con ella en
   la dirección de quien reparte las direcciones en esa red (`172.16.10.1` si la red no lo dice, o `printer.address`).
5. Por esa red le manda por HTTPS la orden `/SET` de la WebAPI de Epson,
   `POST /PRESENTATION/ADVANCED/SETTING/SET?admin_password=<clave de la impresora>` con
   `Content-Type: application/json; charset=UTF-8` y la WiFi del negocio con la dirección en automático:
   `{"NetworkSettings":{"Basic":{"ObtainIPAddr":0},"WiFi":{"WiFiEnable":1,"ConnectionMode":0,"SSID":…,"SecuritySetting":4,"SecurityKey":…}}}`.
   La impresora presenta un certificado firmado por ella misma: la aplicación lo acepta solo en esa conexión, atada a
   la red de la impresora, y solo si es un certificado único firmado con su propia clave. La impresora contesta
   `{"result":"success"}` y se reinicia para aplicarlo.
6. La aplicación suelta la red y Android devuelve la tableta a la WiFi del negocio. Durante un minuto barre otra vez el
   9100 de las mismas redes; la dirección que contesta y antes no contestaba es la impresora. La deja en el registro
   por su dirección, sin MAC, y la devuelve como la búsqueda (`network:<dirección>:9100`, de nombre «Epson WiFi
   (<dirección>)»), lista para darle su función (HUB_APP-F17).
Entra: la WiFi del negocio, su clave y la clave de la impresora, que solo pasan de camino a la impresora.
Sale: la impresora en la WiFi del negocio, en automático, añadida en el registro por su dirección; la tableta, de
vuelta en su WiFi.
Si falla: `printer_network_unavailable` si no se consigue su red (no la emite, la clave no es la suya o la persona
rechaza el diálogo); `printer_settings_not_saved` si no contesta en su red; `printer_not_supported` si contesta, pero
no `200` con `{"result":"success"}`; `printer_unreachable` si en un minuto no aparece ninguna dirección nueva en el
9100; `local_network_permission_denied` sin el permiso de red local.
Lo que dice Epson y lo que no: la red SimpleAP, su clave, su dirección y la orden `/SET` con sus campos salen de la
guía técnica de la TM-m30III (revisión F) y de la especificación de su WebAPI (revisión A); el minuto de espera, de su
nota de que la impresora tarda alrededor de un minuto en reiniciarse con ajustes nuevos. Epson no documenta cómo leer su
MAC en la red del negocio: por eso se encuentra por el barrido y el vigilante no la sigue si el router le cambia la
dirección (HUB_APP-F13 la vuelve a encontrar). Tampoco dice el cifrado de la red SimpleAP: la aplicación la pide como
WPA2, como las demás. Con una unidad delante queda por comprobar todo el recorrido, la clave de su etiqueta, el
certificado que presenta y que el tique de 576 puntos sale bien.
Implicados: HUB_APP-F13, HUB_APP-F17, HUB_APP-F36, PRINTING-F28 (ERPlora/hub)
QA: ninguno todavía

### HUB_APP-F39 Hacer una foto para un campo de una página (Android)
Estado: parcial — sin probar aún en un aparato Android, y el Hub todavía no ofrece «Hacer foto» dentro de la aplicación (BASE-F142 de `ERPlora/hub`)
Actor: cualquier persona del negocio enlazado que adjunta o sube una foto
Pantalla: la aplicación de cámara del aparato
Pasos:
1. En una pantalla que pide una foto hecha en el momento (un campo de archivo de imagen con `capture`; en el Hub,
   «Hacer foto» de la hoja que pregunta de dónde viene el archivo, BASE-F142), la persona lo pulsa.
2. Se abre la aplicación de cámara del aparato, como en Chrome de Android. La persona hace la foto y la acepta.
3. La foto llega al campo de la página como si la hubiera elegido de sus fotos; nada se sube hasta que la pantalla
   lo hace como siempre.
Entra: la foto que hace la cámara.
Sale: la foto en el campo. Queda una copia en la carpeta de imágenes de la aplicación en el almacenamiento del aparato
(`Android/data/<paquete>/files/Pictures`), que Android borra al desinstalarla.
Si falla: cerrar la cámara sin hacer la foto deja el campo como estaba, sin aviso. Un aparato sin aplicación de cámara
abre el selector de fotos de Android. La aplicación no pide el permiso de cámara: no lo declara, y así Android deja
que la foto la haga la aplicación de cámara sin preguntar. Desde Android 11 la aplicación solo encuentra la cámara
porque el manifiesto declara la consulta `android.media.action.IMAGE_CAPTURE`; sin ella, el campo abría las fotos. En
ordenador el campo abre el selector de archivos del sistema.
Implicados: BASE-F142 (`ERPlora/hub`)
QA: ninguno
