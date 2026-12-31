# WORKFLOW — La aplicación instalada · Permisos y avisos

Prefijo: HUB_APP

## Flujos

### HUB_APP-F07 Android pide los permisos en su momento
Estado: parcial — la red local y el Bluetooth no llevan frase: Android 17 concede sola la red local a la aplicación y esta solo la pide, en frío, a una instalación que se quedó sin ella, y el Bluetooth lo pide en frío la búsqueda de impresoras (la pregunta con una impresora Bluetooth emparejada falta verla en una tableta, ERPlora/app#33)
Actor: administrador, responsable, empleado
Pantalla: Pedir permiso
Pasos:
1. Solo en Android. La persona hace algo que necesita un permiso: buscar impresoras (red local, solo en
   Android 17 y solo si le falta, y Bluetooth, desde Android 12 y solo si le falta), darle la WiFi a una
   impresora (red local, solo en Android 17 y solo si le falta), o dar de alta el puesto de impresión,
   abrir la primera comanda o cita, o **iniciar sesión** en un hub con cocina, citas o contador en la campana
   (notificaciones, `notice-permission.ts` de `ERPlora/ui`).
2. Para los avisos, el hub enseña **antes** una frase suya, «Deja que te avisemos», con «Ahora no» y el
   botón de permitir. La red local y el Bluetooth no llevan frase.
3. Si acepta, Android enseña su diálogo (el del Bluetooth y, en Android 17, el de la red local son
   «Dispositivos cercanos»); si dice «ahora no» a la frase, no se vuelve a pedir sola.
4. La aplicación solo pide lo que la operación va a usar: buscar impresoras, la red local y el Bluetooth;
   darle la WiFi a una impresora, la red local; nunca el tique ni el cajón; los avisos, notificaciones. El
   micrófono no lo pide nunca: ERPlora solo recibe texto y, para hablar, la persona usa el micrófono del
   teclado del dispositivo (BASE-F93).
Entra: la operación y la lista de permisos que Android conoce en esta versión: notificaciones desde la 13
(API 33), Bluetooth desde la 12 (API 31), red local desde la 17 (API 37). En versiones
anteriores no se pide lo que no existe (en algunos fabricantes colgaría el diálogo). La red local no se
declara mientras la aplicación apunte a la API 36: así Android 17 se la concede sola, con el permiso de
internet y sin diálogo, como a las demás aplicaciones que aún no apuntan a la 37. Una instalación que la tenía
declarada (hasta la 1.1.44) se queda sin ella al pasar a Android 17, porque Android solo la concede sola a una
aplicación que nunca la tuvo; a esa la aplicación se la pide a Android al buscar impresoras o al darle la WiFi a
una impresora, y con la red local concedida no pregunta nada. Las compilaciones de depuración (la aplicación
local de pruebas) sí la declaran, porque la librería Android de Tauri la añade a toda compilación de depuración:
en ellas Android 17 no la concede solo y la aplicación la pide la primera vez que busca impresoras. Cuando la
aplicación apunte a la API 37 habrá que declararla y pedirla con una frase del hub delante.
Sale: el estado real de cada permiso; un «no» **se contesta, no se rechaza**: sin impresora el TPV tiene
que seguir vendiendo, y un «no» al Bluetooth deja la búsqueda con las impresoras de red. Sin el Bluetooth,
el tique por una impresora Bluetooth se rechaza con `bluetooth_permission_denied` sin preguntar, para no
cortar el cobro. El NFC es un permiso de instalación: no hay diálogo.
Si falla: sin el permiso de red local el barrido y el envío a la red son tiempos de espera, no errores
(Android los bloquea por debajo de la API): sin protección parecería «no hay impresoras» (HUB_APP-F13). Un
manifiesto que declare la red local con la aplicación por debajo de la API 37, o que no la declare desde la 37,
deja a Android 17 sin dársela y toda impresora de red «no contesta» (ERPlora/app#195):
`src-tauri/tests/android_local_network.rs` y el paso «Check hardware permissions on the APK» de la publicación
lo paran antes de publicar.
Después de dos «no» Android deja de mostrar el diálogo para siempre: la salida es HUB_APP-F08. Una página que
no es el negocio enlazado (otro negocio, la web pública, el entorno de pruebas) no puede preguntar ni pedir
ningún permiso: recibe `not_the_linked_hub` y Android no enseña nada (HUB_APP-F10, erplora-old/hub#2642). La
ubicación la pide el navegador integrado y solo para las páginas de ERPlora (cualquier hub, erplora.com y, en
desarrollo, este mismo equipo): una página de otro sitio cargada en la ventana recibe un «no» sin que Android
pregunte, aunque la persona ya la haya concedido para el hub. Android enseña su diálogo de ubicación una sola vez
por petición: un «No permitir» llega a la página como ubicación denegada (`PERMISSION_DENIED`) y la aplicación
sigue en la misma pantalla; con la ubicación ya concedida, precisa o aproximada, la página la recibe sin diálogo.
Un toque posterior vuelve a preguntar a Android, que decide si enseña su diálogo (tras dos «no», ya no).
Ninguna página recibe el micrófono ni la cámara por `getUserMedia`, tampoco el negocio enlazado: la página
recibe `NotAllowedError` y Android no pregunta (una foto se hace con la aplicación de cámara, HUB_APP-F39).
Implicados: HUB_PERIPHERALS-F01, HUB_SHELL-F68, HUB_SHELL-F139, PRINTING-F02, REC_ALTA-F17, BASE-F93
QA: qa-hub-android Fase 2, qa-hub-android Fase 3

### HUB_APP-F08 Volver a activar un permiso negado
Estado: parcial — la red local no tiene su aviso en Sistema ni «Abrir los ajustes»: si está negada, la búsqueda de Impresión dice que se le dé en los ajustes del dispositivo, y «Buscar otra vez» se la vuelve a pedir a Android mientras Android enseñe su diálogo
Actor: administrador, responsable
Pantalla: HUB_SHELL: Sistema
Pasos:
1. Con la red local o los avisos negados, la pantalla lo dice («La búsqueda de impresoras está
   bloqueada» / «Los avisos están desactivados») y ofrece «Permitir la búsqueda» / «Activar los avisos».
2. Si Android aún deja preguntar, vuelve a salir el diálogo.
3. Si ya no, la pantalla ofrece «Abrir los ajustes»: la aplicación abre **su** página en los ajustes del
   sistema; la persona activa el permiso y vuelve.
Entra: el estado de los permisos (`check_permissions`, sin molestar).
Sale: la aplicación abierta en los ajustes; nada guardado.
Si falla: un dispositivo sin esa página (modo quiosco) o una aplicación más antigua que la orden rechaza,
y la pantalla dice dónde ir en vez de quedarse muda («Tu dispositivo no ha vuelto a preguntar. Abre sus
ajustes, busca ERPlora y concédele el acceso a la red local.»). En ordenador no hay estado: la ausencia
del permiso se lee como «no aplica», nunca como «negado». Una página que no es el negocio enlazado no puede
abrir los ajustes de la aplicación: recibe `not_the_linked_hub` (HUB_APP-F10).
Implicados: HUB_SHELL-F68, HUB_SHELL-F139, HUB_SHELL-F140
QA: qa-hub-android Fase 2

### HUB_APP-F09 Red local en ordenador (macOS y Windows)
Estado: parcial — en macOS 15 la aplicación no puede saber si el permiso se negó: la búsqueda vuelve vacía y la pantalla dice que no ha encontrado ninguna impresora (PRINTING-F02) en vez de «dale permiso a la app»
Actor: administrador, responsable
Pantalla: printing: Impresoras
Pasos:
1. **macOS 15 o posterior**: la primera vez que la aplicación habla con una impresora de la red local,
   el sistema pregunta con el motivo que declara la aplicación («ERPlora needs access to your local
   network to find and print to the receipt and kitchen printers in your business.»). La aplicación declara
   los dos servicios que busca (`_pdl-datastream._tcp`, `_ipp._tcp`).
2. Sin respuesta afirmativa, las conexiones expiran en silencio.
3. **Windows**: el paquete de la Store declara acceso a internet y a la red privada; el instalador
   normal no pide nada.
Entra: la respuesta de la persona al sistema.
Sale: nada guardado por la aplicación; el sistema recuerda la respuesta.
Si falla: negado en macOS, la búsqueda no encuentra nada y no hay señal que lo distinga de «no hay
impresoras»; y **imprimir por red también contesta «correcto» y el papel se pierde** (`lib.rs:1370-1394`, la
comprobación solo mira Android). Se arregla en Ajustes del sistema › Privacidad › Red local.
Implicados: HUB_PERIPHERALS-F01, REC_ALTA-F17
QA: ninguno

### HUB_APP-F24 Avisar con el sistema aunque nadie mire la pantalla
Estado: hecho
Actor: sistema
Pantalla: Aviso del sistema
Pasos:
1. Llega una comanda a la cocina, una cita que no salió de este TPV o sube un contador de la campana.
   La página (no la aplicación) decide avisar y manda título, cuerpo, un número de aviso y la pantalla a
   la que lleva.
2. En Android, la página pide antes el permiso de notificaciones (HUB_APP-F07); sin él **no manda el
   aviso** (para no abrir el diálogo de Android a pelo en pleno servicio).
3. La aplicación muestra el aviso del sistema: Windows, con un enlace propio para poder abrirlo desde el
   Centro de actividades; macOS y Linux, esperando el clic; Android, por el plugin de notificaciones,
   después de **apuntar en el dispositivo a qué pantalla lleva ese número** (los últimos 50 avisos), porque
   el plugin no guarda el aviso en el toque (ERPlora/hub#1039), y de **retirar de la bandeja los avisos más
   antiguos de ERPlora** (por la hora en que Android los mostró) si ya hay 40: Android deja de mostrar los
   avisos de una app a partir de 50 sin decir nada, y una tableta que nadie vacía se quedaba sin avisos de
   las comandas nuevas (ERPlora/hub#4359).
Entra: título, cuerpo, número (si cabe en 32 bits) y ruta (solo pantallas del propio hub).
Sale: la notificación; en Android, con la silueta blanca del logotipo de ERPlora en la barra de estado y en la
bandeja, no con la «i» genérica de Android (ERPlora/app#96). En Android la bandeja guarda como mucho los 40
avisos más recientes de ERPlora: **el nuevo siempre sale** y se va el más antiguo; el resumen del grupo que
añade Android no se toca. **Nunca falla hacia arriba**: permiso negado o plataforma que no puede mostrarla se pierde sin rastro y la comanda o la cita siguen. Un número fuera de rango no impide el aviso, solo le quita su destino.
Si falla: un navegador sin aplicación no tiene aviso del sistema. Si Android no deja retirar los avisos viejos,
el nuevo sale igual, y solo se pierde si la bandeja ya tenía los 50. Sin permiso negado no hay otra señal que
el que el aviso no sale (la fila «Los avisos están desactivados» de Sistema lo cuenta).
Implicados: HUB-F60, HUB_SHELL-F64, HUB_SHELL-F65, HUB_SHELL-F66, KITCHEN-F05, KITCHEN-F16
QA: qa-hub-restaurant §7.08

### HUB_APP-F25 Tocar un aviso
Estado: hecho
Actor: administrador, responsable, empleado
Pantalla: Aviso del sistema
Pasos:
1. La persona toca (o hace clic en) el aviso.
2. La aplicación se trae la ventana delante y la página abre **la pantalla de la que avisaba** (la
   conversación, la agenda, la cocina).
3. **Android**: el toque vuelve solo con el número del aviso: el plugin de notificaciones no guarda el
   aviso en él (tauri-apps/plugins-workspace#3550), y su propio `actionPerformed` no dice ni número ni
   pantalla (ERPlora/hub#1039). La aplicación guarda el toque con la pantalla que apuntó al mostrarlo.
   **Con la aplicación abierta o en segundo plano**, avisa a la página de que hay uno esperando
   (`erplora://notice-tapped`), como en el ordenador, y la página lo reclama. **Con la aplicación cerrada
   o matada por el sistema**, la aplicación arranca y la página lo reclama al arrancar. **Ordenador**: el
   clic se guarda y la página lo reclama (la aplicación le avisa de que hay uno esperando). **Windows**:
   cada clic, también desde el Centro de actividades y con la aplicación cerrada, lanza la aplicación con
   un enlace propio (`erplora://notice?...`) que la ya abierta recibe.
Entra: el número del aviso y la ruta con que salió.
Sale: la pantalla abierta; el toque se entrega **una vez**. Si la página es nueva y no recuerda el número,
usa la ruta que el aviso trae, tras comprobar de nuevo que es una pantalla del hub. **El aviso tocado sale
de la bandeja**, también en Android cuando el toque arranca la aplicación cerrada: lo quita el propio
Android, porque el aviso sale pidiéndoselo (ERPlora/app#95).
Si falla: un aviso sin número solo trae la ventana al frente; en Android, también uno cuyo número ya no
está entre los 50 apuntados o cuya pantalla no se pudo apuntar. Una ruta que no es de una pantalla del hub
(otra dirección, `//…`) se descarta. Un aviso que pasó sin clic (macOS, Linux) no abre nada. Solo oye los
toques la página del negocio enlazado: cualquier otra página de erplora.com que enseñe la ventana recibe
`not_the_linked_hub` al suscribirse (erplora-old/hub#2658); la del negocio que se suscribe al arrancar, antes de
terminar de cargar, lo reintenta hasta unos 8 s después de su `load`.
Implicados: HUB_SHELL-F64, HUB_SHELL-F67, KITCHEN-F05
QA: ninguno

### HUB_APP-F26 Seguir a la escucha con la pantalla apagada (Android)
Estado: no hecho — descartado: la aplicación no lleva servicio en primer plano. Mantiene la pantalla encendida mientras está abierta (HUB_APP-F02), como los TPV del mercado, y Google Play no publica una versión con un servicio en primer plano sin declararlo con un vídeo y pasar una revisión manual
Actor: sistema
Pantalla: Aviso del sistema
Pasos:
1. No hay push (decisión vigente, erplora-old/hub#2307) ni servicio en primer plano: los avisos salen de la
   página del negocio mientras la aplicación está abierta.
2. Con la aplicación en pantalla, la pantalla no se apaga sola (HUB_APP-F02, paso 6) y los avisos de la
   comanda, la cita o la campana llegan al momento (HUB_APP-F24).
3. Si alguien apaga la pantalla con el botón o pasa la aplicación a segundo plano, Android la congela a los
   pocos minutos y los avisos llegan cuando se vuelve a abrir.
Entra: nada; la aplicación no ofrece la orden de quedarse a la escucha (`keep_listening`).
Sale: ningún servicio en primer plano ni notificación permanente. El manifiesto final, el del APK, no declara
ningún permiso `FOREGROUND_SERVICE*` ni ningún servicio con tipo.
Si falla: la página del negocio que pide quedarse a la escucha recibe el rechazo de Tauri («Command not
found»), como con la 1.1.34 y la 1.1.35, y sigue sin ella. Si un permiso `FOREGROUND_SERVICE*` vuelve a un
manifiesto (el nuestro o el que trae una librería al fusionarlos), `src-tauri/tests/android_local_network.rs`
y el paso «Check hardware permissions on the APK» de la release se ponen en rojo antes de publicar en ningún
canal. En ordenador no hace falta: la aplicación no se duerme mientras esté abierta.
Implicados: HUB_APP-F02, HUB_APP-F24, HUB-F60, HUB_SHELL-F69, HUB_SHELL-F139, BASE-F113 (ERPlora/hub)
QA: ninguno — no hay comportamiento propio que probar; la pantalla encendida se prueba en HUB_APP-F02

### HUB_APP-F32 Lo que se escribe en la ventana no va al autocompletado del sistema (Android)
Estado: hecho
Actor: sistema
Pantalla: Ventana de ERPlora
Pasos:
1. La persona rellena una ficha del negocio en la tablet (una reserva con el correo y las notas del
   cliente, un cliente, un empleado) y la guarda.
2. La ficha se cierra y la pantalla vuelve a la lista sin más: Android **no** ofrece guardar nada
   («¿Guardar contraseña en el Gestor de contraseñas de Google?») ni sugiere datos guardados al tocar un
   campo.
3. Igual en la página de entrada de erplora.com (HUB_APP-F02): el correo y la contraseña se escriben o
   se pegan a mano cada vez que se pide la cuenta, no solo la primera: el primer arranque, tras cerrar la
   sesión y cuando ya caducó la de erplora.com (dura dos semanas). El gestor de contraseñas del dispositivo
   (el de Google u otro) no rellena ni guarda nada, tampoco el código de entrada. Con PIN, el turno de una
   tablet compartida no pasa por aquí. En esa tablet es lo que se quiere: una contraseña guardada en su
   cuenta de Google la podría rellenar cualquiera; en un teléfono personal se pierde esa comodidad.
Entra: nada.
Sale: nada. La ventana no tiene gestor de autocompletado (`MainActivity.getSystemService` →
`AutofillOptOut`): el WebView lo pide a la actividad una sola vez, Chromium lo da por apagado y no avisa a
Android de ningún campo ni de ningún envío, así que ningún dato de un cliente llega al servicio de
autocompletado que tenga la tablet (el de Google u otro).
Si falla: no se puede encender por página. El WebView coge el gestor una sola vez, así que tampoco lo usa
la entrada de erplora.com. La página tampoco lo puede impedir por su cuenta: `autocomplete="off"` es solo
una pista, y el servicio de Google la ignoró (ERPlora/app#15). Una aplicación anterior a la 1.1.33 sí entrega
las fichas: hay que actualizarla. En ordenador no aplica.
Implicados: HUB_APP-F02, RESERVATION-F06
QA: qa-hub-android Pendiente (tablet con el Gestor de contraseñas de Google: guardar una reserva con correo y notas, y que no salga el diálogo)
