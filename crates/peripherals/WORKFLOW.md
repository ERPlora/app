# WORKFLOW — Periféricos: impresoras y cajón

Prefijo: HUB_PERIPHERALS
Alcance MVP: transversal

> Contrato de comportamiento del crate `erplora-peripherals` (pm#620, pm#621). Se lee antes de tocar
> `crates/peripherals`. Contrastado contra `origin/develop` del hub el 05/10/2026. Lo técnico vive en
> `architecture/hub/crates/peripherals.md` y `architecture/hub/print-queue.md`. La mitad que decide
> **qué** se imprime y **a quién** se le da (la cola del hub, los dispositivos que imprimen, la
> cobertura) es del `WORKFLOW.md` de la raíz del hub, área «Impresión» (`HUB-F190` a `HUB-F207`).

## Para qué sirve y para quién

Es lo que **saca el papel**: el trozo de la aplicación instalada que habla con la impresora y el
cajón. Busca impresoras en la red y las cables por USB del ordenador, recuerda cuáles hay y para qué
sirve cada una, convierte un documento (tique, factura, comanda, cuenta, etiqueta, cierre de caja,
tarjeta del QR de una mesa) en
los bytes que entiende una térmica (ESC/POS), los manda por red (puerto 9100), por la cola del
sistema (USB, solo ordenador) o por Bluetooth (solo Android, que lo hace el complemento de Android),
y manda el pulso que abre el cajón. No tiene pantallas ni decide qué se imprime: lo usan el
**administrador** y el **responsable** (montan las impresoras desde la pantalla «Impresoras» del
módulo Impresión) y, sin saberlo, el **cajero** y la **camarera** cada vez que cobran o disparan una
ronda. Sirve a los dos negocios: la peluquería saca tique y etiquetas; el restaurante, además,
comanda de cocina, de barra y cuenta de la mesa.

**Dónde corre.** Solo dentro de la aplicación instalada (Windows, macOS, Android): el hub no linka
este crate, y un navegador no llega a las impresoras (por eso la pantalla de impresoras dice que
desde el navegador no se puede). Qué dispositivo saca el papel de qué trabajo lo decide el hub (la
cola y sus «hosts»); este crate solo obedece cuando el dispositivo le dice «imprime esto en esa
impresora».

## Referencia adoptada

Ya contrastada en `.claude/agents/qa-hub-restaurant.md` §2 y su sección de hardware (§16) y en
`.claude/qa/qa-hub.md` §8; no se rehace. Se adopta solo esto:

- **ESC/POS por el puerto 9100** ([Epson ESC/POS](https://download4.epson.biz/sec_pubs/pos/reference_en/escpos/)):
  es el lenguaje que hablan las térmicas de Epson, Star en modo emulación, Bixolon y compatibles;
  el puerto 9100 es el «raw printing» estándar. Square y Toast hablan igual con sus térmicas de red.
- **Cola RAW del sistema para USB** (CUPS en macOS y Linux): el fabricante pone el controlador, el
  hub sigue mandando los mismos bytes. Se descartó escribir un controlador por sistema.
- **Impresora = destino, función = para qué sirve** (Toast, Square, Odoo): la impresora no sabe si
  es la de cocina; eso lo dice la función que se le pone (Recibo, Cocina, Barra, Etiqueta). El mapa
  documento → función es del hub.
- **Cajón por la impresora** (RJ11/DK, pulso ESC/POS `ESC p`): lo abre la impresora del tique, no
  hay otra conexión. Square y Toast lo abren con cada pago en efectivo; ERPlora hoy lo abre con
  cualquier pago (dudas abiertas de Impresión).
- **El papel que sale mal es peor que el que no sale** (regla de QA del hub): un documento que no se
  puede componer se rechaza, no se corta en blanco.

## Antes de empezar

- La **aplicación de ERPlora instalada** en el dispositivo que está en la red de la impresora (o con
  el cable USB puesto), abierta en ese puesto. Es lo único que enlaza este crate.
- Una **impresora térmica ESC/POS** encendida: de red (puerto 9100) y en la misma red que el
  dispositivo, por USB en un ordenador con la cola del sistema creada (la instala el controlador
  del fabricante), o Bluetooth emparejada en Android. Una impresora de oficina (A4) no entiende
  ESC/POS: el descubrimiento la marca «a4» cuando la reconoce y la pantalla avisa al darle función.
- En **macOS y Linux** para USB, las herramientas de cliente de CUPS (`lp`, `lpstat`, `lpoptions`,
  `cancel`): macOS las trae; en Linux es el paquete `cups-client`.
- En **Android 17 (API 37) y en macOS 15**, el permiso del sistema de «red local» concedido a la
  aplicación; sin él la búsqueda no se hace y la pantalla lo dice (HUB_APP).
- Configuración paso a paso: la de Impresión (`PRINTING`, «Configuración inicial»); aquí solo cambia
  lo que pasa por debajo.

## Pantallas

Este crate **no tiene pantallas propias**. Lo que hace se ve en la pantalla «Impresoras» del módulo
Impresión (PRINTING-F02 y PRINTING-F03 de `ERPlora/hub`) y en el papel. Cada flujo de abajo dice en `Pantalla:` cuál es la del módulo, o
`ninguna` cuando es algo que ocurre sin que nadie pulse nada.

## Flujos

### HUB_PERIPHERALS-F01 Buscar impresoras en la red
Estado: hecho
Actor: administrador, responsable
Pantalla: printing: Impresoras
Pasos:
1. En la aplicación instalada, la búsqueda la lanza la lupa «Buscar impresoras» de **Impresión → Impresoras**
   (PRINTING-F02): no se hace sola al abrir la pantalla. «Buscar otra vez» la repite.
2. La aplicación mira tres cosas a la vez: quién se anuncia en la red como impresora (mDNS), quién
   contesta en el puerto 9100 en las 254 direcciones de la red de este dispositivo (los tres
   primeros números de su dirección, de .1 a .254) y qué impresoras dicen su MAC cuando se les
   pregunta por difusión con el protocolo de su fabricante.
3. Aparece cada impresora una sola vez, con su nombre y su estado «Lista». La que solo contestó al
   puerto o se añadió por su dirección no trae nombre: la aplicación la manda sin él y la pantalla del Hub
   la llama en el idioma de quien mira («Impresora de red (192.168.1.50)»). Las USB y las Bluetooth ya emparejadas salen en la misma
   lista (HUB_PERIPHERALS-F03; el Bluetooth es del complemento de Android).
Entra: la red del dispositivo (anuncios mDNS `_pdl-datastream._tcp` e `_ipp._tcp`, barrido TCP al
9100) y el permiso de red local que concede el sistema.
Sale: la lista de impresoras; cada una de red queda en el registro de la aplicación con su MAC: la que
dice la propia impresora al preguntarle por difusión (hoy, las de módulo de red Zywell, el de las
Iggual: `ZY0001FIND` al UDP 1460, como hace la utilidad del fabricante; las Xprinter de cable:
`XP0001FIND` al UDP 9000, como hace su SDK; y la iggual WiFi: `HF-A11ASSISTHREAD` al UDP 48899) o,
si no la dice, la que resuelve el sistema por ARP (en Android nunca; en un ordenador con VPN o cortafuegos, a veces no).
Sin MAC igualmente se registra, identificada por su dirección. Una que anuncia IPP (las de
oficina y las AirPrint) sale con la categoría «a4»; las que solo contestan al 9100 salen «sin
clasificar»: no se adivina que sea térmica. Una impresora que se anuncia por mDNS sale además con su
fabricante y su modelo cuando los dice en su anuncio (las claves de la especificación Bonjour
Printing: `usb_MFG` y `usb_MDL`; sin el modelo de `usb_MDL`, el «fabricante y modelo» de `ty` o el
`product` sin paréntesis) y con su nombre en la red local (`<nombre>.local`); aparte de su MAC, no se
le pregunta nada a la impresora (ni SNMP ni órdenes ESC/POS de estado). Una que solo contestó al 9100 no lleva
fabricante ni modelo: es una candidata «sin clasificar», nunca una térmica comprobada. El barrido
sondea de 64 en 64 con 1 s por dirección (unos 4 s si no hay nadie) porque con menos margen una
impresora encendida se perdía sin error.
Si falla: sin permiso de red local la búsqueda no se hace y la aplicación lo dice, en vez de devolver
una lista vacía que se confunde con «no hay impresoras» (HUB_APP pinta el aviso); con cero
resultados no se sabe si la impresora está apagada, en otra red o tras un cortafuegos: se prueba
con la dirección que sale en la hoja de la impresora (HUB_PERIPHERALS-F02). Si el mDNS no arranca,
queda el barrido. Una impresora que solo se anuncia por IPP aparece con el puerto del anuncio (631),
no el 9100.
Implicados: HUB_APP-F07, HUB_APP-F09, HUB_APP-F13, HUB_SHELL-F140, PRINTING-F02, REC_ALTA-F17
QA: qa-hub §8, qa-hub-android §15

### HUB_PERIPHERALS-F02 Añadir una impresora de red por su IP
Estado: parcial — ninguna pantalla llama a la orden que lo hace (HUB_APP-F14): en Impresión › Impresoras, el «+» y «Añadir por su dirección» abren «Nueva impresora» (PRINTING-F03), que guarda la impresora sin probarla
Actor: administrador, responsable
Pantalla: printing: Impresoras
Pasos:
1. La aplicación recibe la dirección que sale en la hoja de configuración de la impresora y el puerto (9100).
2. Llama a esa dirección y espera hasta 3 s.
3. Si contesta, la impresora queda guardada y sale en la lista; si no, no se guarda nada.
Entra: una dirección IPv4 (cuatro números separados por puntos; IPv6 o un nombre de equipo no valen)
y un puerto de 1 a 65535.
Sale: la impresora, marcada como «escrita a mano»: la lista la sigue enseñando en cada búsqueda
aunque el barrido no la vea (suele estar en otra subred o en una wifi aislada), con el estado que le
dé el vigilante (HUB_PERIPHERALS-F05). Nunca se guarda una que no contestó.
Si falla: dirección que no es IPv4 o puerto 0, se rechaza sin llamar a nadie (`invalid_printer_address`);
si nadie contesta en 3 s, `printer_unreachable` y no se guarda. Contestar en el 9100 no prueba que sea una térmica: una láser de oficina
también contesta, y la impresora se guarda como «sin clasificar».
Implicados: HUB_APP-F14, PRINTING-F03, REC_ALTA-F17
QA: qa-hub-android §15

### HUB_PERIPHERALS-F03 Encontrar las impresoras USB del ordenador
Estado: hecho
Actor: administrador, responsable, empleado
Pantalla: printing: Impresoras
Pasos:
1. En un ordenador (macOS o Linux) con la impresora enchufada y su controlador instalado, abre
   **Impresión → Impresoras**.
2. En la misma búsqueda de HUB_PERIPHERALS-F01 aparece también la impresora USB, con el nombre que
   le da el cable (por ejemplo «Star TSP143 (STR_T-001)»).
3. Su estado dice si el sistema la ve preparada («Lista»), parada («Parada»: sin papel, tapa
   abierta, cable fuera o en pausa) o no lo sabe («Desconocido»).
Entra: las colas de impresión del sistema y su estado.
Sale: cada cola USB entra en la lista y en el registro de la aplicación identificada por su nombre
(`usb:<cola>`), así que admite función y nombre como cualquier otra. Solo salen las colas que van
por cable USB: las de red no se duplican. Se pregunta por el estado en el idioma del sistema sin
depender de él (se leen los atributos IPP, no las frases traducidas).
Si falla: si el sistema no tiene las herramientas de CUPS o no responde en 20 s, no salen impresoras
USB y la búsqueda de red sigue funcionando; solo queda un aviso en el registro de la aplicación, no
en pantalla. En Android no hay cola del sistema que consultar, y en Windows no se sabe hacer
(HUB_PERIPHERALS-F08).
Implicados: HUB_APP-F16, PRINTING-F02
QA: qa-hub §8

### HUB_PERIPHERALS-F04 Recordar cada impresora y su función
Estado: parcial — no hay forma de quitarle la función a una impresora ya asignada (solo cambiarla por otra o borrar la impresora)
Actor: administrador, responsable, empleado
Pantalla: printing: Impresoras
Pasos:
1. En la tarjeta de la impresora abre el desplegable «Rol» y elige una función (Recibo, Cocina,
   Barra, Etiqueta).
2. La aplicación recuerda la función aunque se cierre y se vuelva a abrir.
3. Con el tiempo se puede cambiarle el nombre o quitarla de la lista; pero el nombre que se le ponga dura hasta la siguiente búsqueda, que vuelve a poner el del anuncio, el de la cola o ninguno si solo se sabe su dirección.
Entra: la impresora elegida y la función.
Sale: una entrada por impresora en el fichero de dispositivos de la aplicación (`devices.json`, en
su carpeta de datos), con su identificador (la MAC si se conoce y, si no, `network:<ip>:<puerto>` o
`usb:<cola>`), su dirección (y las que tuvo antes, si su MAC apareció en otra: HUB_PERIPHERALS-F05),
su nombre, su función, cuándo se vio por primera y última vez y si está en línea. Las impresoras Bluetooth entran con su MAC y sin dirección. Una impresora que se
vuelve a encontrar conserva su función y la fecha de alta; una MAC que aparece después enriquece la
entrada, nunca la borra: una impresora registrada por su dirección pasa a reconocerse por su MAC la
primera vez que la dice, sin perder su función, su nombre ni su fecha de alta. Un fichero de una versión anterior se completa al cargarlo, sin perder las
funciones ya puestas. La función que elige la persona es **solo de este dispositivo**: que el hub
sepa que este dispositivo imprime esa función es otro paso (HUB-F196).
Si falla: asignar función a una impresora que el registro no tiene («escanea otra vez e inténtalo»);
no pasa si la impresora salió de una búsqueda de esta aplicación. Si el fichero está corrupto o no se
puede leer, la aplicación arranca con el registro vacío y avisa solo en el registro técnico: las
funciones se pierden y hay que volver a ponerlas. No existe la acción de dejar una impresora
sin función. Quitarle la función a una impresora o borrarla del registro **no da de baja al dispositivo en el hub** (HUB-F197): el hub sigue dando la función por cubierta.
Implicados: HUB-F196, HUB_APP-F13, HUB_APP-F17, HUB_APP-F18, HUB_SHELL-F73, PRINTING-F02, PRINTING-F04

Pendiente de enlazar: hub — HUB_APP, el registro de dispositivos de la aplicación instalada y sus órdenes
QA: qa-hub §8

### HUB_PERIPHERALS-F05 Seguir la pista de una impresora que se apaga o cambia de dirección
Estado: parcial — el vigilante solo anota «perdida» o «recuperada» en el registro técnico de la aplicación: ninguna pantalla ni aviso lo cuenta; una impresora sin MAC (en Android, la que no dice la suya por difusión: hoy solo la dicen las de módulo Zywell, como las Iggual) no se recupera si cambia de dirección; ni Bluetooth ni USB se vigilan
Actor: sistema
Pantalla: ninguna
Pasos:
1. La aplicación arranca un vigilante en segundo plano (espera 5 s al empezar).
2. Cada 30 s prueba el puerto de cada impresora de red conocida: si no contesta pasa a «fuera de
   línea», y si vuelve a contestar, a «en línea».
3. Al empezar y cada 120 s pregunta por difusión a las impresoras su MAC (HUB_PERIPHERALS-F01): una
   que contesta desde otra dirección (porque el router le dio una nueva) pasa a esa dirección,
   recuerda la anterior y queda «en línea»; una registrada solo por su dirección toma la MAC que dice,
   sin perder su función ni su nombre. Después, salvo en Android (donde ARP no existe), a las que
   siguen fuera de línea y de las que se conoce la MAC, las busca por ARP en las 254 direcciones de la
   red y hace lo mismo. Una búsqueda
   (HUB_PERIPHERALS-F01) que encuentra la misma MAC en otra dirección hace lo mismo. En Android la
   aplicación tiene tomado, mientras está abierta, el permiso del Wi-Fi para oír difusiones (sin él,
   Android tira las respuestas de las impresoras).
4. Un documento, la hoja de prueba o el pulso del cajón que siguen nombrando la dirección vieja (la
   que guardó el hub al darla de alta) salen por la nueva.
Entra: el registro de impresoras y la red.
Sale: el estado, la dirección y las direcciones anteriores actualizados en el registro; un registro
técnico de cada cambio y de cada trabajo que sale por la dirección nueva. El
estado «fuera de línea» solo lo ve la persona en las impresoras escritas a mano por IP (las de la
búsqueda salen siempre «Lista» porque se acaban de ver contestar).
Si falla: si la aplicación no puede leer su red local, no recupera nada y no lo dice; tampoco si la
WiFi del aparato deja de entregar lo que llega por difusión (visto dos veces en la misma tableta, con Android 16 y
con Android 17, hasta apagar y encender su WiFi: HUB_APP-F34). Con la
impresora apagada el vigilante la marca fuera de línea y ningún trabajo lo sabe (siguen yendo a esa
dirección: HUB_PERIPHERALS-F06). Si otra impresora tiene ahora la dirección vieja, los trabajos que la
nombran son de esa otra; y si dos impresoras pasaron por la misma dirección, no se adivina cuál es:
el trabajo va a la dirección tal como llega.
Implicados: PRINTING-F02
QA: ninguno

### HUB_PERIPHERALS-F06 Sacar un documento por una impresora de red
Estado: parcial — la aplicación contesta lo que pasó con el papel (correcto cuando llegó a la impresora, «impresora inalcanzable» cuando no le llegó nada, «no se sabe si salió» cuando se cortó a medias), y la caja que lo pidió directo avisa con «Reintentar» (HUB_SHELL-F70); pero lo que espera turno vive en memoria (se pierde al cerrar la aplicación), un trabajo de la cola del hub que falla vuelve «fallido» sin que nadie lo vea (HUB_SHELL-F74) y una impresora encendida sin papel se da por impresa (hub#2716)
Actor: sistema
Pantalla: ninguna
Pasos:
1. La caja que cobra o dispara la comanda, si tiene una impresora con esa función, la manda **directamente**
   sin pasar por la cola del hub (`print.ts:381-404`): en ese caso un papel perdido no deja ninguna fila
   en el hub. Si no, el dispositivo que imprime (el que tiene la función en el hub) recibe un trabajo de
   la cola. En los dos casos se lo pasa a la aplicación con la impresora de esa función, el tipo de documento y el documento.
2. La aplicación comprueba que el tipo de documento es uno conocido y compone los bytes ESC/POS
   (HUB_PERIPHERALS-F09 a F13 y F17).
3. Espera su turno en la cola de **esa** impresora y **espera** a que salgan: los trabajos de una
   misma impresora (documentos, hoja de prueba y pulso del cajón) salen de uno en uno y en el orden en
   que llegaron, sin mezclar sus bytes; los de otra impresora no esperan. Una impresora sin nada que
   imprimir no deja nada abierto.
4. Los manda a `<ip>:<puerto>` (la dirección de ahora si la impresora cambió: HUB_PERIPHERALS-F05):
   3 s para conectar y 10 s para escribir. Cuando la impresora se queda todos los bytes, la
   aplicación cierra la conexión y contesta «correcto». Solo reintenta si no llegó a mandar nada
   (no conecta, la rechazan o no contesta): hasta 3 intentos, 2 s entre uno y otro (con la impresora
   apagada, unos 13 s después de pedirlo vuelve «impresora inalcanzable»). Si ya mandó una parte y la
   conexión se corta o se queda parada, **no** lo vuelve a mandar: el papel puede haber salido entero
   o a medias, y repetirlo lo imprimiría dos veces; contesta «no se sabe si salió» y decide una
   persona.
Entra: el identificador de la impresora (`network:<ip>:<puerto>`), el tipo de documento (uno de
ocho: tique, factura, comanda, albarán, etiqueta, cierre de caja, cuenta, genérico) y el documento ya
estructurado (nunca HTML).
Sale: los bytes en el papel y la respuesta a quien lo pidió: «correcto» solo cuando el papel llegó a la
impresora, el error cuando no (hub#2494). Si venía de la cola del hub, el dispositivo la confirma
«hecho» o «fallido» según esa respuesta; si salió directo de la caja, la caja avisa (HUB_SHELL-F70,
F72, F78). El resultado de cada intento se sigue escribiendo también en el registro técnico de la
aplicación. Lo que espera turno vive en memoria: se pierde si se cierra la aplicación. El trabajo no se deduplica aquí (la clave `jobId` viaja pero no se
comprueba): un mismo trabajo mandado dos veces saca dos papeles.
Si falla: antes de ponerlo en la cola sí hay error y vuelve a quien lo pidió: identificador de
impresora mal formado (`invalid_printer_address`), tipo de documento que no se conoce
(`unknown_document_type`), documento que no es un objeto, una cuenta sin líneas o una factura completa
sin los datos que exige (emisor, número, cliente, NIF del cliente, desglose de IVA). Después, con la
impresora apagada o fuera de la red, tras los 3 intentos vuelve «impresora inalcanzable»
(`printer_unreachable`) a quien lo pidió: nada llegó a la impresora y se puede reintentar sin miedo.
Con la conexión cortada o parada después de mandar una parte vuelve «no se sabe si salió»
(`print_outcome_unknown`), sin reintento. La caja que lo mandó directo lo avisa y deja reintentar (HUB_SHELL-F70); un trabajo de la cola
del hub vuelve «fallido» y hoy nadie lo ve (HUB_SHELL-F74). Una impresora sin papel que sigue
aceptando la conexión se queda los bytes: el puerto 9100 no cuenta si hay papel, así que eso sigue sin
detectarse (hub#2716). Mientras se agotan los intentos, una impresora apagada solo retiene sus
propios trabajos.
Implicados: HUB-F199, HUB_APP-F19, HUB_SHELL-F70, HUB_SHELL-F72, HUB_SHELL-F74, HUB_SHELL-F77, HUB_SHELL-F78, PRINTING-F05, PRINTING-F07, PRINTING-F09, PRINTING-F10, PRINTING-F12, REC_ALTA-F17

QA: qa-hub-restaurant §16, qa-hub §8

### HUB_PERIPHERALS-F07 Sacar un documento por una impresora USB
Estado: parcial — la aplicación sabe imprimir por USB, pero el dispositivo no se da de alta en el hub como quien imprime una función cuando su impresora es USB (la puerta de impresión y el alta solo aceptan red y Bluetooth), así que ningún trabajo de la cola llega a una USB: solo sale la hoja de prueba
Actor: sistema
Pantalla: ninguna
Pasos:
1. La aplicación recibe «imprime esto en `usb:<cola>`» con el documento.
2. Antes de mandar nada pregunta al sistema cómo está la cola: si está parada, sin aceptar trabajos
   o con un error (sin papel, cable fuera, en pausa), no manda nada y devuelve el motivo.
3. Manda los bytes a la cola con el título «ERPlora» (para reconocerlo en la ventana de impresión del
   sistema) y sin pasar por los filtros de impresión.
4. Sigue el trabajo hasta 15 s: si sale de la cola, correcto; si sigue allí, lo cancela y devuelve el
   motivo que da el sistema en ese momento.
Entra: el identificador `usb:<cola>` y los bytes ya compuestos; el nombre de la cola se valida (sin
espacios, `/` ni `#`, sin empezar por `-`, hasta 127 caracteres).
Sale: el papel, o un error que vuelve a «Probar» y sale en rojo en la pantalla de Impresión (ningún
trabajo de la cola llega a una USB, así que hoy es el único llamante). Cancelar al vencer los 15 s existe para que un
tique que no salió no aparezca horas después, con un número que la caja ya dio por fallido. Sin
cola interna ni reintentos propios: es directo.
Si falla: «la impresora de la cola `…` no está lista (…); el trabajo NO se mandó», «la cola `…`
rechazó el trabajo: …» o «la impresora aún tenía el tique 15 s después de mandarlo (…); se canceló, así
que NO salió y no aparecerá después». Si las herramientas de CUPS no están, «No se pudo ejecutar
`lp`…». Si el estado no se pudo leer se manda igualmente y se deja al sistema decidir. Si `lp` no
devuelve el identificador del trabajo, se da por mandado sin comprobar que salió.
Implicados: HUB-F199, PRINTING-F02
QA: qa-hub §8

### HUB_PERIPHERALS-F08 Impresora USB en Windows
Estado: no hecho — Windows no tiene cola RAW (el sistema de colas de Windows no se maneja desde este crate); hub#1269
Actor: sistema
Pantalla: ninguna
Pasos:
1. En un ordenador con Windows, con la impresora USB enchufada, abre **Impresión → Impresoras**.
2. La impresora USB aparece en la lista y admite función.
3. Un trabajo de la cola sale por ella.
Entra: la cola de impresión de Windows y su nombre.
Sale: el papel, con la misma garantía de aviso que HUB_PERIPHERALS-F07 (no sale = se dice).
Si falla: hoy, en Windows no se listan colas USB (el comando de CUPS no existe) y una impresora
asignada a una cola USB falla con «No se pudo ejecutar `lp`». Una impresora térmica de Windows se
usa hoy por red (IP).
Implicados: PRINTING-F02
QA: ninguno

### HUB_PERIPHERALS-F09 Sacar el tique o la factura
Estado: parcial — con una impresora de red apagada, la caja que lo mandó avisa y deja reintentar (hub#2494), pero un tique que iba por la cola del hub vuelve «fallido» sin aviso (HUB_PERIPHERALS-F06)
Actor: sistema
Pantalla: ninguna
Pasos:
1. Un cobro, o una reimpresión desde Ventas o Facturas, manda el documento compuesto por Ventas.
2. El papel sale así, de arriba abajo: si lleva QR fiscal, el texto «QR tributario:» y el QR, de
   unos 35 mm de lado en el rollo de 58 y en el de 80 mm (la norma de VeriFactu pide entre 30 y
   40 mm), y debajo la leyenda «VERI*FACTU»; el nombre del negocio, su dirección, su NIF y su teléfono; el
   número del tique («Tique: …» en español, nunca «Ticket» ni «tiquet») y la fecha del cobro; el cajero y el cliente si vienen; las líneas y, debajo de
   cada una, los platos de su menú y sus suplementos (uno por renglón, sin importe) y, al final, la nota que
   escribió una persona, con «>», partida por palabras y sin salirse al margen; el subtotal, el IVA, el descuento y el total; el pago como en
   la pantalla: la forma de pago con su importe («Tarjeta 2,20», «Efectivo 5,00»; un cobro mixto,
   «Efectivo + Tarjeta», en una sola línea) y, debajo, «Cambio» solo si hay cambio, nunca «Entregado»;
   el QR «pide tu factura» si el documento lo trae; la cabecera y el pie del negocio; «Gracias»; y, si el negocio puso un
   enlace propio, su nota y un QR más pequeño.
3. Una **factura completa** lleva además el título de factura (o factura rectificativa), el
   desglose de IVA por tipo (porcentaje, base y cuota), el NIF y el nombre del cliente.
4. La marca «DUPLICADO» sale solo con un `true` explícito, debajo de los datos del negocio. «QR tributario:» y «VERI*FACTU» son textos que manda el productor, no fijos.
5. Se corta el papel.
Entra: el documento estructurado que compone `sales` (o `invoice`); la fecha llega en `date`, ya escrita en
el reloj del negocio («21/11/2026 15:41») y la misma en el original y en toda copia, y sale tal cual (sin
ella, o vacía, la hora del dispositivo); la moneda llega con su escala de
decimales (euro 2, yen 0, dinar 3) y su símbolo en `currency_symbol` («€», «CHF»), y el idioma con
`locale`.
Sale: el papel. La aplicación no inventa nada fiscal: imprime lo que trae el documento, y rechaza
una factura completa que no trae emisor, número, cliente, NIF del cliente y desglose de IVA, en vez de
cortar un papel que parece factura y no lo es.
Si falla: un documento que no es un objeto se rechaza («un documento es un objeto JSON de campos que
imprimir»). Un campo que falta sale en blanco o con su valor por omisión (nombre «ERPlora» si el
negocio no trae el suyo): el papel no avisa. Un tique sin QR fiscal sale igual, sin marca: que el QR
llegue o no es de Ventas (SALES) y de la cola (el tique puede salir antes de que esté listo, y la
pantalla avisa «El tique salió antes de que estuviera listo su QR de VeriFactu»).
Implicados: HUB_APP-F15, HUB_SHELL-F76, PRINTING-F07, PRINTING-F08, SALES-F01
QA: R-09, qa-hub §8

### HUB_PERIPHERALS-F10 Sacar la comanda de cocina o barra
Estado: parcial — con una impresora de red apagada, la caja que la disparó avisa y deja reintentar esa estación (hub#2494), pero una comanda que iba por la cola del hub vuelve «fallida» sin aviso (HUB_PERIPHERALS-F06)
Actor: sistema
Pantalla: ninguna
Pasos:
1. Una ronda disparada, un aviso de urgencia o el pase marcado como lista manda la comanda.
2. El papel deja arriba tres líneas en blanco, por donde el cocinero lo engancha en el riel sin tapar
   la mesa, y sale con la palabra «COCINA» grande, el número de la comanda y, debajo, «URGENTE»,
   la alergia o «DUPLICADO» cuando los hay, la etiqueta de la mesa en doble tamaño (en doble ancho si
   cabe en una línea), el camarero, la ronda (solo a partir de la segunda) y la hora del envío de la
   ronda, también en una copia reimpresa.
3. Cada línea sale en negrita y doble altura, «2x Bacalao»; los suplementos, en negrita y sangrados
   debajo; la nota del camarero con «>>» y sin realce, partida por palabras y sangrada; las líneas de un menú, agrupadas bajo su nombre
   y sangradas.
4. Tras la última regla quedan dos líneas en blanco y se corta el papel. Los márgenes son los mismos
   en papel de 58 y de 80 mm, en modo texto y en modo gráfico; el tique de venta y los demás papeles
   no los llevan.
5. El vale de anulación de una ronda cancelada o de un plato anulado en el TPV (HUB_SHELL-F78) es esta misma comanda: «ANULADA · Mesa 4» (o «PLATO ANULADO · Mesa 4» para un solo plato) donde va la mesa y cada plato con la cantidad en negativo («-2x Croquetas», «-0,5x Flan»); el signo sale tal cual, nunca se redondea a positivo.
Entra: el documento que compone `kitchen` (o el shell): número, etiqueta de sala, camarero, ronda,
hora (`time`, «17:06», tal cual; sin ella, o vacía, la del dispositivo), prioridad y líneas con cantidad, nombre, suplementos, nota y menú.
Sale: el papel. La función (Cocina o Barra) la decide el hub; esta parte pinta lo mismo en las dos.
Si falla: un documento que no es objeto se rechaza antes de imprimir. Con un campo sin rellenar sale
con su valor por omisión (cantidad 1). Sin comprobar que sea una comanda: una comanda sin líneas sale
con la cabecera y nada más.
Implicados: HUB_SHELL-F72, HUB_SHELL-F78, KITCHEN-F08, KITCHEN-F17, PRINTING-F10
QA: qa-hub-restaurant §08, qa-hub-restaurant §16

### HUB_PERIPHERALS-F11 Sacar la cuenta de la mesa
Estado: parcial — con una impresora de red apagada el error ya vuelve a quien la pidió (HUB_PERIPHERALS-F06, hub#2494), y que la persona lo vea depende de Ventas, que es quien la pide (el aviso con «Reintentar» del shell cubre el tique, la comanda y el vale, no la cuenta); por la cola del hub vuelve «fallida» sin aviso
Actor: sistema
Pantalla: ninguna
Pasos:
1. El camarero pide la cuenta (o el cajero la del cliente) antes de cobrar.
2. El papel sale con el título «CUENTA», el negocio, la mesa (o el cliente), la fecha en que se pidió
   (`date`, tal cual; sin ella, la del dispositivo), las líneas con sus platos,
   sus suplementos y su nota, como en el tique, los totales y un aviso de que **no es una factura**, partido por palabras al ancho del
   papel. Se corta.
Entra: el documento «cuenta» que compone `sales`, con sus líneas.
Sale: el papel, sin serie, sin forma de pago y sin QR fiscal: la numeración se gasta al cobrar y aún no
hay registro de facturación. Un papel que pasa por factura sería un problema legal, no estético.
Si falla: una cuenta **sin líneas** se rechaza («una cuenta tiene líneas que cobrar; este documento no
trae ninguna (¿es la forma de la pantalla, con `lines`?)») en vez de cortar un papel en blanco con
total 0,00.
Implicados: PRINTING-F09
QA: R-08

### HUB_PERIPHERALS-F12 Sacar la etiqueta de un código de barras
Estado: parcial — sale en la impresora térmica de tiques con corte, no en una impresora de etiquetas (no habla ZPL, TSPL ni EPL), y Inventario manda el SKU, no el EAN
Actor: sistema
Pantalla: ninguna
Pasos:
1. Desde la ficha de un producto, Inventario manda imprimir su etiqueta.
2. El papel sale con el nombre del producto, el código de barras con sus cifras debajo y el precio
   en grande, con la cantidad a la que se refiere si no es por una unidad («32,00 € / kg»). Se corta.
Entra: nombre del producto, código, precio y, en `price_per`, la cantidad a la que se refiere el precio
(`kg`, `100 g`; vacía en un precio por unidad) (Inventario, INVENTORY-F25).
Sale: el papel. El código sale como **EAN-13** si son 12 o 13 cifras (con 12, la impresora calcula la
última) y como **CODE128** si no (solo los caracteres imprimibles; el resto sale como `?`); vacío o de
más de 250 caracteres, se imprime el texto entre corchetes. Se configura la altura (80 puntos) y el
ancho del módulo.
Si falla: sin código, sale el nombre y el precio sin código; sin precio, sin precio; sin `price_per` (un Hub
anterior) o con algo que no es texto, el precio solo. El cajón de la
etiqueta es el de un tique: una impresora de etiquetas de rollo no entiende estos bytes.
Implicados: INVENTORY-F25, PRINTING-F12
QA: qa-hub §8

### HUB_PERIPHERALS-F13 Sacar el cierre de caja, el albarán o un documento genérico
Estado: parcial — el informe de caja ya lo pide Caja (CASH_REGISTER-F16, por la cola de recibos de PRINTING-F17); el albarán y el genérico siguen sin productor, así que hoy no salen
Actor: sistema
Pantalla: ninguna
Pasos:
1. Un productor manda un documento de cierre de caja, de albarán o genérico.
2. El **informe de caja** sale titulado «INFORME PARCIAL (X)» si la sesión sigue abierta y «CIERRE DE
   CAJA (Z)» si ya está cerrada (lo dice el número de sesión que manda Caja, «<número> (X)» o
   «<número> (Z)»), como los titula la pantalla de Caja. Debajo, la sesión, la fecha que manda Caja
   (`date`: el cierre en el Z, el momento de pedirlo en el X), el cajero, el
   fondo de apertura y una línea por cada cifra que manda Caja, ya en el idioma de quien imprime:
   ventas por forma de pago, devoluciones, entradas, salidas, invitaciones, el esperado y, en el Z,
   el contado y el descuadre. La aplicación no calcula ninguna diferencia propia: el descuadre es el
   de Caja (contado menos esperado), y el esperado sale una sola vez.
   Un informe que no dice X ni Z (otro productor) sale como «INFORME DE CAJA», nunca como cierre (puede
   ser de una sesión abierta), con su fondo de apertura, su saldo de cierre y sus líneas.
3. El **albarán** sale con número, fecha, cliente, dirección de entrega, líneas («2x Bacalao») y una
   línea para la firma.
4. El **genérico** sale con título y una línea «clave: valor» por campo, sin formato.
Entra: el documento estructurado de quien lo pida.
Sale: el papel. El informe de caja sin `date` y el albarán, que no trae fecha, salen con la hora del
dispositivo.
Si falla: como el resto: un documento que no es objeto se rechaza; un campo que falta, en blanco.
Implicados: PRINTING-F16, PRINTING-F17, CASH_REGISTER-F16
QA: ninguno

### HUB_PERIPHERALS-F14 Hacer una hoja de prueba
Estado: hecho
Actor: administrador, responsable, empleado
Pantalla: printing: Impresoras
Pasos:
1. Pulsa «Probar» en la tarjeta de la impresora.
2. Sin perfil, sale una hoja corta: una raya, el nombre del negocio en grande (o «ERPlora» si no llega),
   el aviso de que la impresora responde, la fecha y la hora como en el resto del papel («20/12/2026
   13:19», en los dos idiomas) y la impresora como la nombra la lista de impresoras del Hub: su conexión
   y su dirección («Conexión: Red» y «Dirección: 192.168.100.154:9100»). Un identificador que la
   aplicación no entiende sale tal cual, como dirección. Se corta.
3. Con el perfil de la impresora sale el **tique de diagnóstico**: la misma cabecera y, debajo, los
   símbolos de moneda (€ $ £ ¥ ₹), las letras del español (á é í ó ú ñ Ñ ü ¿ ¡) y del rumano (ă â î ș ț),
   las cuatro formas de letra (normal, negrita, doble alto, doble ancho), un bloque de importes
   alineados a la derecha, una regla con un dígito por columna y el ancho («80 mm, 48 columnas, 576
   puntos»), un QR, un código de barras y el perfil escrito con las palabras del formulario de la
   impresora del Hub, nunca con el nombre interno de un valor: «Modo de impresión: Gráfico», «Orden
   gráfica: Raster (GS v 0)», «Juego de caracteres: CP858», «Tabla de caracteres» y «Corte automático».
   Cada línea cabe en el rollo: la que no cabe sigue en la siguiente, partida por palabras.
   En modo texto, lo que la tabla de la impresora no tiene de una muestra o de su título («Español» con
   CP852) sale como «?» con una línea que lo dice, para que se vea qué hace esa tabla; un tique normal con
   ese carácter saldría como imagen, y este sigue siendo texto con cualquier tabla y en los dos idiomas. Corta
   solo con el corte automático y nunca abre el cajón.
4. Si el documento trae `encoding_probe`, sale en su lugar el **tique de prueba de codificación**, haya
   perfil o no y sea cual sea su modo, siempre como texto de la impresora: la impresora no dice qué
   tabla tiene, así que se elige mirando el papel. Lleva un título («Busca el euro bien impreso», en
   ASCII y sin palabras que pidan tilde porque aún no hay tabla elegida) y una línea por candidata, en
   su orden: su tabla (`ESC t n`, si la trae), su letra en doble alto y doble ancho y la muestra
   «€ á ñ» en su codificación.
   Empieza por `ESC @` y `FS .`; una candidata UTF-8 empieza su línea con `ESC @`, como un trabajo
   UTF-8, y la siguiente de un byte vuelve a mandar `FS .`, para que cada línea salga como saldrían
   sus tiques. Donde la tabla no tiene el euro se escribe «EUR», como en sus tiques, y una letra que no
   tiene se omite: nunca un «?». Al final vuelve a la tabla 0 y corta si el perfil tiene el corte
   automático (sin perfil, siempre). Nunca abre el cajón.
Entra: el identificador de la impresora, y opcionalmente el nombre del negocio, el idioma (si no
llegan, sale «ERPlora» y en español), el perfil de la impresora y, para la prueba de codificación, la
lista de candidatas que arma el Hub en `encoding_probe` (hasta 12, cada una
`{ "label", "encoding", "code_table" }`, con `code_table` nulo si no elige tabla).
Sale: la hoja, por la cola interna si es de red (F06) y directa si es USB o Bluetooth. Va en el idioma
del hub, firmada con el nombre del negocio, y no pasa por la cola del hub.
Si falla: con una impresora de red que no contesta, tras los intentos de HUB_PERIPHERALS-F06 (unos
13 s) vuelve «impresora inalcanzable» (hub#2494). Con USB o Bluetooth, el error de la impresora vuelve
en el momento. En los tres casos sale en rojo en la pantalla. Una prueba de codificación vacía, con
más de 12 candidatas o con una codificación que la aplicación no conoce se rechaza antes de imprimir
(`invalid_payload`).
Implicados: HUB_APP-F15, HUB_APP-F20, PRINTING-F05
QA: qa-hub §8

### HUB_PERIPHERALS-F15 Abrir el cajón
Estado: parcial — al cobrar solo se abre con una impresora de «Recibo» de red o Bluetooth del dispositivo que cobró (una USB nunca); si no se abre nadie lo sabe (el error se descarta en `print-on-sale.ts:195`)
Actor: sistema
Pantalla: ninguna
Pasos:
1. Con «Abrir cajón al cobrar» activado, un cobro hecho en este dispositivo abre el cajón (HUB-F207).
2. La aplicación manda a la impresora del tique el pulso que abre el cajón: por el pin 2 del conector
   (lo normal) o por el pin 5 si quien lo pide lo indica.
3. El cajón se abre.
Entra: la impresora (red o Bluetooth al cobrar; USB solo si alguien llamara a la orden directamente, y hoy nadie lo hace) y el pin (2 por omisión; cualquier valor distinto de 2 se
trata como pin 5).
Sale: cinco bytes en la impresora; nada guardado y nada avisado al hub. No pasa por la cola del hub:
tiene que hacerse aquí y ahora, desde el dispositivo que está junto a la impresora. En una de red
toma turno en la cola de esa impresora (HUB_PERIPHERALS-F06), así que nunca cae en medio de un tique
que se está imprimiendo: sale justo después.
Si falla: una impresora de red que no contesta devuelve error a quien lo pidió, con los plazos y los
intentos de HUB_PERIPHERALS-F06 («impresora inalcanzable»); una USB o Bluetooth, igual. Ese error se pierde antes de llegar a la persona (HUB-F207).
Un pulso por el pin equivocado no da error: el cajón simplemente no se abre.
Implicados: HUB-F207, HUB_APP-F21, HUB_SHELL-F71, PRINTING-F13, SALES-F01

QA: qa-hub §8, qa-hub-restaurant §16

### HUB_PERIPHERALS-F16 Ajustar el papel: ancho, caracteres, idioma y corte
Estado: parcial — el logo del negocio solo sale con el papel en modo gráfico
Actor: sistema
Pantalla: ninguna
Pasos:
1. Sin perfil (un Hub o una web anteriores al perfil), el papel es el de siempre, byte a byte: 32
   columnas, la tabla clásica de las térmicas (cp437) sin reiniciar la impresora ni elegir tabla, el euro
   como «EUR» y una letra con tilde que cp437 no tiene sin la tilde («CRUSTÁCEOS» sale «CRUSTACEOS»).
2. Con perfil, el ancho es el del rollo: 32 columnas en 58 mm (384 puntos) y 48 en 80 mm (576 puntos),
   la fuente A de la impresora; las rayas, los importes alineados a la derecha y el reparto de los textos
   largos cuentan columnas, no bytes.
3. **Modo texto**: primero se reinicia la impresora (`ESC @`); con una codificación de un byte (cp437,
   cp850, cp852, cp858 o Windows-1252) se sale del modo chino de dos bytes (`FS .`), haya tabla o no,
   porque muchas térmicas baratas arrancan en él, vuelven a él tras `ESC @` y en él cada byte desde 0x80
   sale como «?» y la tabla elegida no se aplica; después se elige la tabla del perfil si tiene una
   (`ESC t n`) y el texto va en la codificación del perfil. En UTF-8 no se manda `FS .`. El euro sale como el euro de esa tabla (cp858 y Windows-1252) y como «EUR» en
   las que no lo tienen. Si el trabajo lleva un carácter que la tabla no tiene, sale entero en modo
   gráfico, nunca con un «?».
4. **Modo gráfico**: el papel se dibuja en la aplicación como una imagen de un bit del ancho del rollo,
   con la fuente Noto Sans Mono Medium incluida (latín con sus extensiones, griego, cirílico y los
   símbolos de moneda), ajustada a la rejilla de puntos para que cada trazo salga de dos o tres puntos,
   oscuro y parejo (dibujada sin ajustar, un trazo caía entre dos puntos y salía de uno en unas letras
   y de dos en otras), y se manda con el comando del perfil: `GS v 0`, `GS ( L` o `ESC *` (columnas de 24 puntos,
   con el interlineado a 24 puntos y devuelto al de la impresora después). La imagen va en bandas de
   240 puntos de alto como mucho, para no desbordar el búfer de una impresora barata. Negrita, doble
   alto y doble ancho se distinguen como en el modo texto; el QR se dibuja en la imagen con su margen y
   el mismo tamaño de módulo que el QR de la impresora; el código de barras sigue siendo el de la
   impresora (`GS k`), entre dos bandas, porque cualquier impresora ESC/POS lo dibuja más nítido.
5. Los textos salen en el idioma del documento (español o inglés; otro idioma sale en español) y las
   comillas tipográficas, las rayas largas y los puntos suspensivos se cambian por sus equivalentes
   simples. Los importes, las cantidades y el tipo de IVA llevan el separador decimal de ese idioma, como
   la pantalla: «10,00» en español y «10.00» en inglés, sin separador de miles; lo que el productor manda
   ya escrito como texto sale tal cual. Si el documento trae `currency_symbol` (texto de uno a cinco
   caracteres), cada importe del tique, la factura, la cuenta, el informe de caja y la etiqueta lo lleva
   donde lo pone el formato de moneda de CLDR para ese idioma: detrás y con un espacio en español
   («26,50 €», «-1,00 €»), delante en inglés («€26.50», «-€1.00») y separado por un espacio si el símbolo
   acaba en letra o punto («CHF 26.50»). Las cantidades y el tipo de IVA no lo llevan. Sin el campo, vacío,
   más largo o que no es texto, el importe sale sin símbolo, como antes, y el trabajo no se rechaza.
   Donde la tabla de la impresora no tiene el símbolo sale como cualquier otro texto: el euro, «EUR» sin
   perfil o con una tabla sin euro; otro símbolo, el trabajo entero como imagen.
6. Los textos largos (dirección, cabecera, pie, notas) se parten por palabras al ancho, sin cortar una
   palabra por la mitad. Los importes acaban en la última columna del rollo, con su símbolo; un concepto
   que no cabe con su importe se parte por palabras y el importe se queda en su primera línea (una sola
   palabra más ancha que el hueco sale sola y el importe debajo), así la impresora nunca parte un importe.
7. **Logo**: si el tique, la factura completa o la cuenta traen `logo` y el papel sale en modo gráfico
   (también el que pasa a gráfico porque a su tabla le falta un carácter), el logo se dibuja centrado en
   lo alto del papel, con medio renglón de aire debajo, en los dos anchos de rollo. En el tique y la
   factura con QR fiscal va justo debajo del QR y su leyenda, encima del nombre del negocio: la AEAT
   quiere el QR antes que todo lo que imprime el sistema, y el logo lo imprime el sistema. La aplicación
   no descarga ni decodifica imágenes: `logo` trae `width` (en puntos, múltiplo de 8, hasta 384, el
   ancho del rollo de 58 mm), `height` (hasta 200 puntos) y `data`, en base64, con `height` filas de
   `width / 8` bytes, de izquierda a derecha, el bit más alto primero y 1 para negro. En modo texto y sin
   perfil no sale, y el papel es el mismo byte a byte que sin el campo; la comanda y los demás
   documentos no lo dibujan nunca.
8. Al final, tres saltos de línea y el corte parcial; con un perfil sin corte automático, solo los saltos.
Entra: el documento, su `locale`, su `currency_symbol`, su `logo` y, opcionalmente, el perfil de la impresora (`paperWidth`, `printMode`,
`graphicCommand`, `encoding`, `codeTable`, `autoCut`). Un campo que no conoce se ignora; un valor
desconocido se rechaza («invalid_payload»).
Sale: bytes ESC/POS con alineación, negrita, doble alto y doble ancho y códigos de barras de la
impresora; el QR de la impresora en modo texto (modelo 2, corrección M, hasta 7 KB) y dibujado en la
imagen en modo gráfico. El QR fiscal lleva el módulo, en puntos enteros, que deja su lado más cerca
de 35 mm según lo largo que sea su enlace (un enlace más largo necesita más módulos, cada uno más
pequeño); el de «pide tu factura», módulo de 4 puntos, y el promocional, de 3. El logo del documento,
solo en modo gráfico; ninguna otra imagen.
Si falla: sin perfil, un carácter que no está en cp437 sale como `?`; con perfil no. Un texto de una sola
palabra más ancho que la línea se deja entero y la impresora lo dobla (en modo gráfico, la imagen lo
pasa a la línea siguiente). Unas pocas letras dobles de un solo carácter (ǅ, ǈ, ǋ, ǲ, Ƣ) se dibujan
cortadas en modo gráfico, porque la fuente les da dos celdas. Datos que no caben en un QR rechazan el
trabajo en modo gráfico («invalid_payload»). Un logo mal formado (un ancho que no es múltiplo de 8 o
pasa de 384, un alto de más de 200, un `data` que no es base64 o no mide `width / 8 × height` bytes) se
deja fuera con una línea en el registro: el papel sale sin logo y el trabajo no se rechaza.
Implicados: PRINTING-F06
QA: ninguno

### HUB_PERIPHERALS-F17 Sacar la tarjeta del QR de una mesa
Estado: hecho
Actor: sistema
Pantalla: ninguna
Pasos:
1. En Pedidos online › Códigos QR, el negocio pulsa «Imprimir en la impresora de tiques» en la ventana de la
   tarjeta de una mesa («Ver QR») o en la de la hoja de todas: el Hub deja en la cola de Impresión una tarjeta
   por mesa para la impresora de la función Recibo, y la aplicación del dispositivo que la atiende la saca.
   Las demás ventanas de QR del Hub (la página web, el chat, los menús y los encargos para recoger) mandan el
   mismo papel con sus palabras.
2. El papel sale centrado y, de arriba abajo: lo que hace escanear («Escanea para pedir», en negrita y
   partido por palabras al ancho), el QR de la página de la mesa, el nombre de la mesa en grande (negrita,
   doble alto y, si cabe, doble ancho; si no cabe, solo doble alto, para que la impresora no lo parta) y
   su zona debajo. Se corta.
Entra: el documento «tarjeta del QR» (`qr_card`): `qr_data`, la dirección de la página de la mesa;
`title`, la mesa («Mesa 4»); `detail`, la zona; y `scan`, lo que hace escanear. Las palabras las pone el
Hub en el idioma del negocio.
Sale: el papel. El QR lleva el módulo, en puntos enteros, que deja su lado más cerca de 35 mm según lo
larga que sea la dirección, como el QR fiscal: se lee desde el asiento y, con su margen blanco, cabe en
el rollo de 58 mm. En modo gráfico se dibuja en la imagen, en los dos anchos de rollo.
Si falla: una tarjeta sin `qr_data` (o vacía, o que no es texto) se rechaza («invalid_payload») en vez de
cortar una mesa sin código; sin `scan` o sin `detail`, el papel sale sin esa línea. Una aplicación anterior
a este papel rechaza el trabajo («unknown_document_type») y la cola del Hub lo enseña fallido con ese
motivo: no imprime otra cosa en su lugar.
Probado en la tableta Android (Lenovo, Android 17) con la aplicación 1.1.44 y la Iggual TP EASY 80 WiFi en modo
gráfico (raster, 80 mm): una tarjeta de mesa con una dirección de 110 caracteres y la de la página web de un negocio
de pruebas llegaron a la impresora por la cola del Hub, que las dio por impresas al primer intento, en unos 3 s.
Nadie miró el papel: esos mismos bytes, pasados a imagen, dan un QR que otro lector lee con la dirección mandada,
letra a letra. La dirección tenía la forma de la de una mesa, pero no abre ninguna página.
Implicados: ONLINE_ORDER-F02, WEBSITE-F09, CHAT-F04, COMBO-F18, ONLINE_ORDER-F12 (ERPlora/hub)
QA: ninguno

## Cobertura contra la referencia

| Elemento | Estado | Flujo |
|---|---|---|
| Buscar impresoras de red (mDNS y barrido al 9100) | hecho | F01 |
| Añadir una impresora por IP | parcial: ninguna pantalla llama a la orden | F02 |
| Impresora USB (macOS, Linux) | parcial: se lista y se prueba; no recibe nada de la caja, de la cola ni del cajón | F03, F07 |
| Impresora USB en Windows | no hecho | F08 |
| Impresora Bluetooth (Android) | complemento de Android (HUB_APP); aquí solo se valida el identificador | F06 |
| Función por impresora recordada | parcial: no se puede quitar | F04 |
| Vigilar la impresora y recuperarla tras un cambio de IP (y seguir imprimiendo en la nueva) | parcial: sin aviso; sin MAC (ni ARP ni respuesta del fabricante) no hay recuperación | F05 |
| Cola por impresora de red, con reintento solo de lo que no llegó | parcial: en memoria | F06 |
| Aviso cuando el papel no sale | parcial: la red devuelve el error a quien lo pidió (la caja avisa con «Reintentar»; la cola del hub no avisa); sin papel no se detecta por red; USB comprueba y cancela | F06, F07 |
| Tique con QR fiscal, «DUPLICADO» y QR promocional | parcial: la hora es la de imprimir | F09 |
| Factura completa con desglose de IVA | hecho | F09 |
| Comanda con etiqueta de sala, ronda, suplementos y urgente | parcial: la hora es la de imprimir | F10 |
| Cuenta no fiscal | parcial: con la red apagada el error vuelve a Ventas; el aviso con «Reintentar» del shell no la cubre | F11 |
| Etiqueta con código de barras nativo | parcial: térmica de tiques, no de etiquetas | F12 |
| Cierre de caja, albarán, genérico | parcial: el informe X/Z lo pide Caja; albarán y genérico sin productor | F13 |
| Tarjeta del QR de una mesa | hecho | F17 |
| Hoja de prueba | hecho | F14 |
| Cajón (pin 2 y pin 5) | parcial: nunca por USB, error descartado, sin plazo | F15 |
| Ancho 58 y 80 mm | hecho con perfil; sin perfil, 32 columnas | F16 |
| Modo texto con tabla y codificación del perfil, y modo gráfico | hecho con perfil | F16 |
| Logo en el papel | parcial: solo en modo gráfico; en modo texto y sin perfil no sale | F16 |
| Báscula | no existe (dudas abiertas) | — |
| Lector de códigos de barras | no aplica: es un teclado para el sistema | — |

## Datos: de quién es cada dato

- **Propios del crate** (en el dispositivo, no en el hub): el registro de dispositivos
  (`devices.json`): impresoras de red, USB y Bluetooth conocidas, su función, su nombre, su MAC (cuando
  la dice la impresora o la resuelve ARP), su dirección, las que tuvo antes y si están en línea. Una fila por impresora y dispositivo.
- **Del hub**: la cola de trabajos, las funciones, el mapa documento → función y los «hosts» de
  impresión (HUB-F190 a HUB-F207). Este crate no los lee ni los escribe: recibe un trabajo ya
  entregado.
- **De Ventas, Cocina, Inventario**: el contenido del documento. El crate no guarda ninguno: lo compone
  en bytes y se olvida.
- **Datos personales** (inventario RGPD): ninguno persistente. El documento que se imprime (nombre,
  NIF y dirección del cliente en una factura; mesa y camarero en una comanda) pasa por la memoria de la
  aplicación y por el registro técnico solo en su forma de error (identificador de trabajo y motivo, no
  el documento). Lo único guardado que identifica algo es la MAC y la dirección de las impresoras (de
  la empresa, no de personas) y el nombre que se le puso a cada una.

## Reglas que no se rompen

- **Un tipo de documento desconocido se rechaza**, nunca sale como «genérico»: una comanda que sale
  mal se descubre cuando falta el plato. El vocabulario es el mismo, de ocho, que el de la cola del hub.
- **Un documento que no es un objeto, una cuenta sin líneas y una factura completa sin los datos que la
  hacen factura se rechazan antes de imprimir**: el papel que sale mal es peor que el que no sale.
- **La cuenta de la mesa no lleva serie, ni forma de pago ni QR fiscal, y lleva el aviso de que no es
  una factura.** El tique solo lleva «DUPLICADO» si se pide con un `true` explícito.
- **Un USB que no está listo no recibe el trabajo y, si lo acepta y no lo saca en 15 s, se cancela**:
  salvo que CUPS no deje leer la cola o no devuelva el identificador del trabajo (entonces se da por mandado sin seguirlo), no queda un tique detenido que salga horas después.
- **La impresora se identifica por su transporte**: `network:<ip>:<puerto>`, `bluetooth:<mac>` o
  `usb:<cola>`; cualquier otro identificador se rechaza al entrar, no dentro de una conexión.
- **Una impresora que no contestó no se guarda al añadirla por IP**, y una búsqueda sin permiso de red
  local no devuelve una lista vacía: dice que no pudo mirar.
- **El registro conserva lo que la persona decidió**: volver a encontrar una impresora conserva su
  función y su fecha de alta (el nombre no: lo repone la búsqueda).
- **No se adivina que una impresora sea térmica.** Solo el anuncio IPP la marca «a4»; el resto queda
  «sin clasificar».

## Lo que NO hace, a propósito

- No decide qué documento sale por qué impresora, ni guarda cola de trabajos que sobreviva a cerrar la
  aplicación: eso es del hub (cola, mapa y hosts).
- No tiene controlador por sistema operativo: USB va por la cola RAW del sistema; no usa `libusb`, ni
  WebUSB, ni OPOS.
- No maneja el escáner de códigos: lo trata el sistema como un teclado.
- No habla lenguajes de impresoras de etiquetas (ZPL, TSPL, EPL) ni de oficina (PCL, PostScript).
- No descarga ni decodifica imágenes: el logo del negocio llega del Hub ya en puntos, y no imprime
  ninguna otra imagen.
- No guarda historial de lo que imprimió.
- No lee ni maneja básculas.
- No abre el cajón desde el hub ni de forma manual («sin venta»): solo con un cobro, desde el
  dispositivo que cobró (HUB-F207).

## Dudas abiertas

Se resuelven con `market-decision`; no las decide el worker.

1. **Báscula** (SALES-F10, INVENTORY-F26 dicen «no existe»): la mitad de software está en `sales` y la
   mitad de hardware (leer la báscula y emitir `erplora:scale-weight`) es hub#1217, abierta con
   `prio:P1` y `area:hardware`; `TODO-MVP.md` la sitúa en «Profundidad de vertical», que se vende
   después del primer cliente. ¿Es un flujo `no hecho` de este documento ahora, o una línea de «Lo que
   NO hace» hasta el cliente que la pida?
2. ¿Entra **Windows USB** (hub#1269) en el MVP, o basta la IP en esa plataforma?
3. ¿Debe la hora del papel ser la del documento (la venta) y no la de imprimir? Hoy es la del
   dispositivo; una reimpresión o un tique que espera en cola sale con otra.

## Fuentes contrastadas

Contra `origin/develop` del hub (05/10/2026). Una línea por discrepancia; manda el código.

- **`architecture/hub/print-queue.md` («Tarde, no perdido»)** y el guion `qa-hub-restaurant` §10/§16
  («impresora sin papel/offline: el trabajo queda pendiente y la UI informa»): con una impresora de red
  del propio dispositivo apagada, la caja avisa y deja reintentar (hub#2494), pero el trabajo no
  queda pendiente en la cola y uno que venía de la cola del hub vuelve «fallido» sin aviso (F06).
- **`architecture/hub/crates/peripherals.md`** presenta el crate como «el camino vivo» de la cola; hoy
  lo recorren la impresión directa de la caja y los trabajos que el hub entrega a un dispositivo con impresora de red o Bluetooth, la hoja de prueba y el cajón; una USB solo recibe la hoja de prueba («Probar»): ni tiques, ni comandas, ni trabajos de la cola, ni el cajón al cobrar (F07, F15).
- **`hand-book/hub/11-app-instalada-y-hardware.md`** no nombra USB, Bluetooth, ni el cajón: la
  documentación para la persona sobre hardware es el capítulo del módulo Impresión.
- **Pantalla Impresoras** (`status`): el crate devuelve estados que la pantalla no traduce (`busy`,
  `error`, `offline` salen sin traducir; la pantalla solo traduce «ready», «stopped» y «unknown»).
