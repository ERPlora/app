# WORKFLOW — La aplicación instalada · Instalar y enlazar

Prefijo: HUB_APP

## Flujos

### HUB_APP-F01 Instalar la aplicación
Estado: parcial — Google Play: la ficha pública existe y enseña la 1.1.28 («Updated on Sep 19, 2026», comprobado el 2026-11-11; solo España según el `TODO-ANDROID.md` del hub viejo, que no está en este repo, sin volver a comprobar), que no deja entrar con el SaaS nuevo (app#11); la 1.1.34 y la 1.1.35 están solo en el track `internal` (`GOOGLE-PLAY.md`); Microsoft Store: la ficha `9P5C0XP1GS69` es pública y se actualizó el 2026-11-08 con la release 1.1.35; el `.dmg` de macOS se construye sin notarizar y el hub no ofrece descarga para macOS
Actor: administrador, responsable
Pantalla: HUB_SHELL: Sistema
Pasos:
1. **Android**: instala «ERPlora» desde Google Play (único canal para clientes; no hay APK suelto).
2. **Windows**: instálala desde Microsoft Store (canal principal, MSIX que la Store firma) o con el
   instalador `.exe`/`.msi` que ofrece erplora.com (sin firmar: Windows avisa con SmartScreen).
3. **macOS**: abre el `.dmg` y arrastra ERPlora a Aplicaciones. Va sin notarizar: la primera vez,
   botón derecho → Abrir.
4. Ábrela (HUB_APP-F02). Desde un navegador, **Sistema** ofrece la descarga que corresponde al
   dispositivo y la oculta dentro de la propia aplicación.
Entra: el instalador del canal; en el instalador de Windows y en el de la Store, el esquema
`erplora://` queda registrado al instalar: `erplora://hub/…` abre un negocio (HUB_APP-F03) y `erplora://signed-in?code=…` cierra el inicio de sesión con Google de Android (HUB_APP-F02).
Sale: la aplicación `com.erplora.app` con su versión (la de `tauri.conf.json`, única fuente: cada publicación la toma tal cual y crea el tag `v<versión>`; el 2026-11-11, 1.1.35) y su canal
(`play`, `msstore` o `direct`), horneado al compilar en Android y deducido en ejecución en Windows
(una copia que corre desde `WindowsApps` es `msstore`). Ante la duda es `direct`, a propósito.
Si falla: Windows muestra su aviso de editor desconocido; macOS, el de desarrollador no verificado;
Android sin Play no hay camino de instalación del cliente; una tablet que entregamos preparada lleva
la copia firmada por Play instalada por cable (HUB_APP-F35). En Linux solo hay `.deb` y AppImage de
QA, sin canal anunciado.
Implicados: HUB_SHELL-F138, REC_ALTA-F16, SAAS_PUBLIC-F33, HUB_APP-F35
QA: qa-hub-android Fase 0

### HUB_APP-F02 Primer arranque: entrar y abrir el negocio
Estado: hecho
Actor: administrador, responsable, empleado
Pantalla: Ventana de ERPlora
Pasos:
1. Abre la aplicación recién instalada: no recuerda ningún negocio, así que carga la página de entrada
   de erplora.com (`/shell/`).
2. Inicia sesión o crea la cuenta. Registrarse no crea el negocio: hace falta un paso más en erplora.com, «¿Cómo se llama tu negocio?» o, desde «Abre tu hub» sin ninguno, «Crear hub gratuito» → «Crea tu hub» con su nombre. En Android, el correo y la contraseña se escriben a mano: la ventana no usa el autocompletado del sistema (HUB_APP-F32).
   En Android, «Continue with Google» no carga Google en la ventana, que no ve las cuentas del dispositivo: la aplicación
   crea un secreto propio, carga `/auth/app/start/` de erplora.com con su huella y abre `/auth/app/google/` en una pestaña
   del navegador del dispositivo, encima de la aplicación. Ahí Google ofrece «Elige una cuenta» con las cuentas de la tableta;
   al elegir una, el navegador dice que ya ha entrado y ofrece «Abrir la app de ERPlora» (`erplora://signed-in?code=…`).
   La aplicación carga `/auth/app/finish/` con ese código y su secreto y la ventana queda dentro de erplora.com, donde iba
   (el `next` de la entrada) o en la entrada. En el ordenador, «Continue with Google» sigue dentro de la ventana, como antes.
3. Con un solo negocio listo, entra solo; con varios, elige uno en «Abre tu hub» (cada tarjeta enseña
   su rol y, si aún se despliega, «Preparando tu hub… esta página se refresca sola»).
4. El SaaS lleva la ventana al negocio con la marca `?shell=1` (`/shell/open/<id>/` responde con una
   redirección). Como la ventana viene de la página de entrada del SaaS, la aplicación **enlaza** ese negocio
   (desde ahora es el único que usa el hardware, HUB_APP-F10), recuerda **el origen** de esa dirección y abre
   el negocio a pantalla completa, sin barra de direcciones.
5. Cierra y vuelve a abrir: entra directa en el negocio, sin pasar por el SaaS.
6. En Android, con la aplicación visible en primer plano, la pantalla no se apaga sola por inactividad.
   El botón físico la apaga como siempre y, al pasar la aplicación a segundo plano, Android vuelve a decidir
   cuándo apagarla. No hay un ajuste para desactivar este comportamiento.
Entra: la cuenta del SaaS; la dirección del negocio. Solo se recuerda `<etiqueta>[.<etiqueta>…].erplora.com`
(**incluye `www` y `pre`, que son el SaaS, y cualquier subdominio**; el apex `erplora.com` no) o el bucle local
(`127.0.0.1`/`localhost`, `http` o `https`, **cualquier puerto**), también en la copia de producción.
Sale: el origen en el fichero `hub.url` de la carpeta de datos de la aplicación, y el identificador de
instalación `device.id` la primera vez (HUB_APP-F06). Se escribe cada vez que la ventana enlaza un negocio,
también si es el mismo que ya estaba: el fichero es lo único que dice dónde arranca la aplicación. No se guarda
ninguna contraseña ni sesión aquí: la sesión vive en la ventana (almacenamiento del origen del hub). En Android,
la ventana lleva `FLAG_KEEP_SCREEN_ON`, sin permisos nuevos ni servicio en primer plano: Android aplica la
bandera solo mientras esa ventana está visible.
Si falla: `/auth/app/start/` y `/auth/app/finish/` solo se cargan cuando los pide la aplicación, una vez cada uno: un enlace de cualquier página a ellos se rechaza, en todas las copias, y otra aplicación que atrape `erplora://signed-in` tiene el código sin el secreto. Una vuelta sin un inicio de sesión en curso (la aplicación se cerró mientras tanto) no hace nada: la persona vuelve a pulsar «Continue with Google». Sin pestaña del navegador, `/auth/app/google/` se abre en el navegador mismo; si el inicio de sesión no puede empezar, la ventana dice que no se ha podido abrir el navegador. Una página que se lleva a sí misma, o a otro negocio, con `?shell=1` sin venir del SaaS (la web
pública, otro negocio) **no se enlaza ni se recuerda**: el negocio enlazado sigue siendo el que era
(erplora-old/hub#2504). Un destino que no es de la plataforma (el marcador viene de un enlace ajeno) **no se
recuerda** y no queda rastro (la aplicación no instala ningún destino para sus registros); un `hub.url` editado a mano o de una versión sin el
filtro se revalida al leerlo y, si no vale, se arranca en el SaaS. Sin red, HUB_APP-F11. Un negocio con
dominio propio no tiene hardware en la aplicación (ver «Qué puede hacer cada página»).
Implicados: HUB_SHELL-F02, REC_ALTA-F16, SAAS_AUTH-F19, SAAS_DASHBOARD-F02, SAAS_DASHBOARD-F07, SAAS_PUBLIC-F78, ACCOUNTS-F06
QA: qa-hub-android Fase 0, qa-hub-android Fase 1; qa-hub-android Pendiente (tras la release, con la tablet desbloqueada: superar el tiempo de apagado en primer plano, pasar a segundo plano y comprobar el botón físico)

### HUB_APP-F03 Abrir un negocio desde un enlace
Estado: hecho
Actor: administrador, responsable, empleado
Pantalla: Ventana de ERPlora, «¿Abrir … en este dispositivo?»
Pasos:
1. En el SaaS o en un correo, pulsa «Abrir» en la aplicación (un enlace `erplora://hub/<dirección>`).
2. Si el enlace lleva al **negocio enlazado**, la aplicación va a él sin preguntar: si estaba cerrada, arranca
   directa en él; si estaba abierta, la misma ventana salta a él. En ordenador nunca se abre una segunda ventana.
3. Si lleva a **otro negocio** (o el dispositivo no tiene ninguno enlazado: instalación nueva o recién cambiado de
   negocio), la aplicación **pregunta antes** con un diálogo del sistema, nunca de la página: «¿Abrir
   <dirección> en este dispositivo?» / «Open <dirección> on this device?», con el aviso de lo que se entrega
   («Este dispositivo está enlazado a <el actual>. Si abres <dirección>, a partir de ahora usará la impresora, el
   cajón y el lector de tarjetas de este dispositivo, y la aplicación lo abrirá cada vez que arranque.»; sin la
   primera frase si no hay ninguno enlazado) y los botones «Abrir» y «Cancelar» («Open», «Cancel»); en ordenador
   el botón por defecto (Intro) es «Cancelar», porque el lector de códigos del mostrador teclea un Intro tras cada lectura. Si estaba
   cerrada, arranca primero donde lo haría sin enlace (el negocio recordado, con su chequeo de HUB_APP-F05, o el
   SaaS) y pregunta encima. En ordenador va en español salvo que el sistema diga otro idioma (entonces en inglés);
   en Android, igual con el idioma del dispositivo (`AlertDialog` del plugin propio, que ninguna página puede
   abrir ni contestar).
4. Con «Abrir», la aplicación **enlaza** ese negocio y lleva la ventana a él; queda recordado como en
   HUB_APP-F02. Con «Cancelar», cerrando el diálogo, Atrás o tocando fuera, no cambia nada: el mostrador sigue
   en su negocio, con su hardware.
5. Si la aplicación no está instalada, no pasa nada en el sistema: la página que lanzó el enlace espera
   800 ms y lleva el navegador al negocio por https (o a la descarga si la aplicación es obligatoria).
Entra: un enlace con exactamente una pieza tras `hub/`: una dirección `*.erplora.com` (incluidos `www` y `pre`;
mayúsculas o minúsculas) o un bucle local con **cualquier** puerto numérico (`hub_url_for_host`); y, si es otro
negocio, la respuesta de la persona.
Sale: la ventana en `https://<dirección>/?shell=1` (tras «Abrir» si es otro negocio); nada más. La dirección se
reconstruye solo desde el nombre: ni consulta ni fragmento ni parámetros se leen.
Si falla: un enlace que no cuadra (otro dominio, el apex, con usuario, con puerto, con más trozos) no
hace nada, en silencio y a propósito: el que decide qué mostrar es el navegador que lo lanzó. Un
negocio inexistente sí se acepta (se valida la forma, no la existencia) y se pregunta igual. Si el diálogo no
puede enseñarse o no contesta «Abrir», el enlace **no se sigue** (ni enlaza ni navega); sin quien pregunte (iOS,
que no se construye) tampoco (erplora-old/hub#2644). Un enlace `erplora://notice` no es una navegación: es el clic en un aviso (HUB_APP-F25).
Implicados: HUB_SHELL-F19, SAAS_DASHBOARD-F06
QA: ninguno

### HUB_APP-F04 Cambiar de negocio
Estado: hecho
Actor: administrador, responsable
Pantalla: HUB_SHELL: Barra superior
Pasos:
1. Dentro de la aplicación (no en un navegador), pulsa el icono «Cambiar de negocio».
2. Lee «¿Cambiar de negocio?» y confirma con «Cambiar» (o «Cancelar», o toca fuera: es un no).
3. Antes de olvidar nada, el hub cierra su sesión en el servidor (espera su respuesta hasta 10 s) y después borra
   lo que guarda en el navegador del dispositivo, menos el identificador del dispositivo y la respuesta a los
   avisos. La sesión de erplora.com sigue abierta: es la que enseña la lista de negocios.
4. Solo entonces olvida el negocio recordado y lleva la ventana a la lista de negocios del SaaS
   (`/shell/?choose=1`), que fuerza la lista aunque solo haya uno.
5. Elige uno, otro o el mismo: se recuerda como en HUB_APP-F02 y la aplicación arranca en él a partir de entonces,
   también tras cerrarla. Volver al anterior (con su enlace o desde la lista) pide
   entrar otra vez, con la cuenta o con el PIN.
Entra: la confirmación de la persona.
Sale: la sesión cerrada en el hub; en el almacenamiento del origen del negocio anterior solo quedan el
identificador del dispositivo y la respuesta a los avisos (`changeBusiness` en `base/frontend/lib/change-business.ts`
de ERPlora/hub, el mismo camino que el 410 de HUB_APP-F05); el fichero `hub.url` borrado y el negocio desenlazado
(ninguna página maneja el hardware hasta elegir otro). **Se conserva `device.id`** (ancla de la sesión única por dispositivo): reasignar una caja a otro
local no obliga a desinstalar (en Android, desinstalar lo destruiría).
Si falla: si el hub no cierra la sesión (sin conexión, un error o sin respuesta en 10 s), «¿Cambiar de negocio?» lo
dice y no se olvida ni se borra nada: la persona sigue dentro, con su sesión, y puede volver a intentarlo (olvidar el
negocio con la sesión abierta la dejaría abierta para quien vuelva a él). Si es la aplicación la que no puede olvidarlo,
la sesión ya está cerrada y el diálogo pide cerrar la aplicación y volver a abrirla. Sin ventana no falla, simplemente no navega. Con un solo negocio, sin
`?choose=1` el SaaS lo volvería a abrir al instante; por eso este camino lo lleva.
Implicados: HUB_SHELL-F16, SAAS_DASHBOARD-F07, BASE-F61 (ERPlora/hub)
QA: qa-hub-android Fase 1

### HUB_APP-F05 Olvidar un negocio que ya no existe
Estado: hecho
Actor: sistema
Pantalla: Ventana de ERPlora
Pasos:
1. Al arrancar con un negocio recordado, la ventana ya está abierta en él; en segundo plano la
   aplicación le hace una petición `HEAD` (6 s de plazo).
2. Si contesta 404 o 410 (el negocio se borró), la aplicación olvida `hub.url`, lo desenlaza y lleva la
   ventana al SaaS. Cualquier otra respuesta —viva, sin sesión, caída— o ningún contacto: lo conserva.
3. Además, si estando dentro el negocio contesta 410 (ya no existe), el hub cierra la sesión como en HUB_APP-F04
   (lo que guarda en el navegador, borrado) y solo después pide olvidar (`forget_hub` sin lista forzada); como
   `forget_hub` navega toda la ventana, la persona acaba en `/shell/` del SaaS, no en la página del negocio borrado
   (en un navegador, en esa página, con el camino de vuelta a ERPlora).
Entra: el `hub.url` y la respuesta del negocio.
Sale: el fichero borrado y la ventana en el SaaS. La asimetría es a propósito: olvidar de más obliga a
rehacer el alta; olvidar de menos deja una pantalla fea que se arregla sola.
Si falla: sin red no olvida nada (HUB_APP-F11). Sin confirmar: qué contesta hoy la dirección de un negocio pausado (servicio a cero réplicas) desde que el borde dejó Cloudflare; si fuera un 404, la aplicación lo olvidaría como si se hubiera borrado. Con un enlace de apertura al negocio enlazado (HUB_APP-F03) no corre el
chequeo, para no llevarse por delante lo que se acaba de pedir; con uno a otro negocio sí corre, sobre el recordado, mientras se pregunta. Se ve el 404 un instante antes del
SaaS.
Implicados: SAAS_DASHBOARD-F23, SAAS_DASHBOARD-F24
QA: qa-hub-android Fase 1

### HUB_APP-F06 Saber qué equipo es este
Estado: hecho
Actor: sistema
Pantalla: ninguna
Pasos:
1. Al iniciar sesión, el hub pregunta a la aplicación quién es.
2. La aplicación contesta un identificador único de esta instalación (lo crea la primera vez y lo guarda
   fuera de la ventana, así que sobrevive a limpiar los datos del navegador integrado), el tipo de
   cliente (`hub-desktop` en ordenador, `hub-mobile` en Android; pero la página lo convierte en `hub-desktop`
   antes de mandarlo, `device.ts:231`, y el SaaS distingue la tablet solo por la plataforma), el sistema (windows, macos, linux,
   android) y el canal (`play`, `msstore`, `direct`).
Entra: nada; lee su carpeta de datos.
Sale: `X-Device-Id`, tipo y plataforma, que el hub usa para la sesión única por dispositivo y para el modo
compartido/personal. Sobrevive a cerrar sesión y a cambiar de negocio; se pierde al desinstalar (en
Android) o al borrar la carpeta de datos.
Si falla: si no puede crear su carpeta de datos, devuelve error y la página usa el identificador que el
navegador integrado se acuña y guarda en el origen (`browserDeviceId`), que se pierde al limpiar los datos de
la ventana. Un origen sin juego `default` ni
`onboarding` ni siquiera puede preguntar (ver «Qué puede hacer cada página»).
Implicados: HUB-F137, HUB-F139
QA: qa-hub-android Fase 0

### HUB_APP-F10 Cada página tiene su juego de permisos
Estado: parcial — el binario publicado deja pasar el bucle local (`127.0.0.1:8787` y `:5173`) y lo acepta como negocio enlazado, con el hardware (erplora-old/hub#2643)
Actor: sistema
Pantalla: ninguna
Pasos:
1. Cada vez que la ventana enseña una página, Tauri comprueba el origen contra los tres juegos de «Qué
   puede hacer cada página» (primera puerta, por patrón).
2. Una orden nativa desde un origen que no la tiene concedida se rechaza antes de ejecutarse.
3. Si la pasa y es una orden de la aplicación, del plugin de Android (`plugin:erplora-android`: permisos, voz del
   sistema, salir de la aplicación, abrir sus ajustes; erplora-old/hub#2642) o del plugin de avisos (`plugin:notification`:
   escuchar los toques; erplora-old/hub#2658), la segunda puerta (`src/hub_link.rs`) mira el origen de la
   página que enseña la ventana: si no es el del negocio enlazado, **o esa página aún no ha terminado de
   cargar** tras llegar desde otro origen, contesta `not_the_linked_hub` sin ejecutarla. La espera existe
   porque la dirección de la ventana cambia al EMPEZAR la navegación mientras la página que la pidió sigue
   ejecutándose: sin ella, otra página podría mandar la ventana al negocio y pedir el cajón acto seguido. Solo
   `device_context`, `forget_hub` y `shell_retry` se saltan esta comprobación. La versión de la aplicación no
   la da el plugin `plugin:app` de Tauri, que no se puede envolver y ningún juego concede, sino
   `erplora_bridge_status`, detrás de la puerta (erplora-old/hub#2658).
4. Qué negocio está enlazado lo decide la aplicación: el recordado al arrancar, el de un enlace
   `erplora://hub/…` tras contestar «Abrir» (HUB_APP-F03), o el que el SaaS elige con `?shell=1` (HUB_APP-F02); se desenlaza al
   cambiar de negocio o al olvidar uno borrado (HUB_APP-F04, F05).
5. El negocio recordado y la lista de destinos de un enlace salen de una regla parecida pero **no idéntica** a la de
   los juegos: se recuerda el bucle local con cualquier puerto y `https` sobre bucle local (`lib.rs:617-619`), que
   el juego `default` no autoriza (solo `:8787` y `:5173`): puede quedar recordado un origen que no imprime.
Entra: el origen de la página y el negocio enlazado.
Sale: órdenes aceptadas o rechazadas (`not_the_linked_hub`; se anota la orden y el origen con `log::warn!`,
que hoy no llega a ningún destino); nada guardado.
Si falla: un origen fuera de la plataforma no puede pedir `device_context`; el apex no puede tocar el
hardware; otro negocio, la web pública, el entorno de pruebas o el bucle local no lo tocan si no son el
negocio enlazado; sin estado de enlace o sin poder leer la dirección de la página, la puerta se cierra; una
página que manda la ventana al negocio enlazado y pide el hardware antes de que este cargue recibe
`not_the_linked_hub`; otra página que pide los permisos de Android, la voz del sistema o sacar a la persona de
la aplicación recibe `not_the_linked_hub` y Android no enseña nada; otra página no oye los toques de los avisos
ni lee la versión de la aplicación (`not_the_linked_hub`), y la página del negocio enlazado que se suscribe a los
toques o pide la versión antes de terminar de cargar lo reintenta hasta unos 8 s después de su `load` (y si esa carga no llega a terminar, el negocio queda sin hardware hasta la siguiente
página que cargue); y la orden de reintentar de la pantalla de espera solo existe para la página incluida (un
origen remoto no puede mover la ventana). Una orden declarada y sin permiso generado la caza el test `tests/shell_surface.rs:247-300`; una orden no
concedida se rechaza en ejecución.
Implicados: HUB_SHELL-F162
QA: ninguno

### HUB_APP-F11 Cuando no hay conexión con el negocio
Estado: hecho
Actor: sistema, administrador, responsable, empleado
Pantalla: Sin conexión a internet
Pasos:
1. Un vigilante de la aplicación comprueba la red: al arrancar, a la vez que la primera carga, en cada
   navegación a una página remota y, mientras todo va bien, **nunca más** (duerme sin temporizador).
2. La comprobación es un `HEAD` a la raíz del origen de la página (6 s de plazo). Cuenta **cualquier
   respuesta** como red viva, aunque sea 404 o 502; solo un fallo de transporte (DNS, conexión, plazo)
   cuenta como caída.
3. Con **dos** fallos seguidos (entre 2 y 14 s: 2 s de espera más el plazo de cada sondeo) la ventana pasa a «Sin conexión a internet»; uno solo no, porque
   un cambio de wifi o un portal cautivo se ven igual.
4. Mientras la pantalla de espera está puesta, la aplicación vuelve a comprobar a los 4, 8 y 16 s y
   después cada 30 s (`retry_delay` en `connectivity.rs`); en cuanto contesta, **devuelve sola la ventana** a donde estaba.
   La pantalla se queda en el historial de la ventana: si Atrás vuelve a ella (una página que no toma el
   botón, como la de entrar de erplora.com), la aplicación comprueba en el acto y, con red, la ventana vuelve
   a la página de la que venía.
5. Si una comprobación falla y la siguiente contesta con la ventana todavía en su página, la **vuelve a cargar**:
   esa página se cargó sin red, y lo que se ve puede ser la página de error del sistema o una ventana en blanco.
   Es lo que pasa en una tablet que arranca en ERPlora antes de que conecte el wifi: entra sola en cuanto hay red.
6. «Reintentar» comprueba ya: el botón se desactiva y sale «Comprobando la conexión…», que se queda al menos
   1 s a la vista para que cada toque se note (sin red, la comprobación falla en milésimas). Si hay red, la
   ventana vuelve siempre, llegara como llegara a la pantalla; si no, «Sigue sin conexión…» y el botón se
   puede volver a pulsar.
7. En Android, si a los 30 s de abrirse la ventana no ha pintado nada (ni una página, ni la de error del
   sistema, ni la pantalla de espera) y la aplicación está delante, la aplicación se reinicia sola una vez:
   pasa a segundo plano, termina su proceso y vuelve a la misma pantalla en uno nuevo, en unos 3 s. Es lo
   que pasa en las tablets con MediaTek tras cerrar la aplicación a la fuerza: el sistema no deja arrancar
   el proceso que pinta la página y la ventana se quedaría en blanco con la red funcionando. Si la ventana
   sigue en blanco tras el reinicio, no lo repite hasta pasados 10 minutos.
Entra: el último origen al que fue la ventana.
Sale: la ventana en la pantalla de espera o de vuelta; sin datos guardados.
Si falla: si no puede construir la comprobación se queda en la pantalla de espera. En Android cada
comprobación fallida deja en logcat (etiqueta `erplora`) la dirección y lo que contestó el sistema (el nombre
no resuelve, conexión rechazada, plazo agotado), igual que el motivo de no poder construirla, cada cambio de
pantalla y el reinicio de una ventana que no pintó (o que no se repite); en ordenador no queda registro. Con red pero con el servidor del negocio caído y el borde contestando, no hay pantalla
de espera (es lo que el borde sirva). No es la franja «sin conexión» de dentro del hub (eso lo pinta el
hub, `HUB_SHELL`).
Implicados: HUB_SHELL-F13, HUB_SHELL-F14, REC_ALTA-F16
QA: qa-hub-android Fase 4

### HUB_APP-F12 En la copia de Google Play, solo páginas del SaaS que no cobran
Estado: parcial — los cambios de página por dentro del panel del SaaS (sin recargar la página) y lo que se abre en el navegador del sistema no pasan por la lista (erplora-old/hub#1918, abierta)
Actor: sistema
Pantalla: Aviso «Esta página no está disponible en la aplicación.»
Pasos:
1. Solo la copia de Google Play. Antes de seguir cualquier página de erplora.com (el apex, `www` y
   `pre`), la aplicación comprueba una lista corta: entrar, registrarse, verificar el correo, recuperar la
   contraseña, el segundo factor, elegir negocio y el salto que entra en él tras «Abrir», las
   invitaciones, la cuenta sola y lo legal.
2. Una página que no está en la lista (precios, el panel con facturación, el mercado público) **no se
   carga**: la ventana se queda donde estaba y sale el aviso.
3. La portada del SaaS (`/`) lleva al inicio de la propia aplicación en vez de enseñarse.
Entra: la dirección a la que va la ventana.
Sale: nada guardado (la aplicación anota el origen y la ruta, nunca la consulta, pero no hay destino para ese
registro).
Si falla: el aviso va en español o inglés según el dispositivo. El aviso **no nombra otro sitio al que
ir** (hacerlo sería lo que Play prohíbe). Los negocios, la pantalla de impresión y el resto de copias
(Store, instalador) siguen todo como antes.
Implicados: SAAS_DASHBOARD-F209, SAAS_PUBLIC-F74
QA: qa-hub-android Fase 4

### HUB_APP-F35 Preparar una tablet Android para entregarla y que arranque en ERPlora
Estado: parcial — la copia firmada por Google Play que se baja de la consola lleva la comprobación del instalador de Play y, en una tablet sin cuenta de Google, salta a Google Play y se cierra; quitarla es un ajuste de la consola de Play («La comprobación del instalador de Play» en `GOOGLE-PLAY.md`). La pantalla de inicio y el script de preparación están hechos desde la versión que trae el alias `HomeScreen` encendido de fábrica; la 1.1.38 lo trae apagado y no sirve: Android no deja a `adb shell` encender un componente de una aplicación publicada
Actor: ERPlora (quien prepara la tablet)
Pantalla: Ventana de ERPlora; ninguna propia: se prepara por cable con `scripts/prepare-tablet.sh`
Pasos:
1. La tablet va **sin cuenta de Google**: la pone el cliente, porque los datos son suyos. Se activan las
   opciones de desarrollador y la depuración USB, se pone el bloqueo de pantalla en **Ninguno** (Ajustes ›
   Seguridad › Bloqueo de pantalla) y se enchufa al ordenador.
2. Se corre `scripts/prepare-tablet.sh <copia.apk>` con la **copia firmada por Google Play sin la
   comprobación del instalador**, que es la que Google Play actualiza cuando el cliente inicia sesión con su
   cuenta (la de la página de descargas se abre, pero va firmada con otra clave y Play no la actualiza). Con
   varias tablets enchufadas, `ANDROID_SERIAL=<número de serie>` elige una.
3. El script, por orden y parando en el primer fallo: instala la copia (`adb install -r`); deja la pantalla
   siempre encendida mientras está enchufada (`stay_on_while_plugged_in 7`, lo que en las opciones de
   desarrollador es «Pantalla activa»); comprueba que el bloqueo de pantalla está en Ninguno; elige ERPlora
   como pantalla de inicio (`cmd package set-home-activity` con su alias `HomeScreen`); comprueba que Android
   abre ERPlora como pantalla de inicio y dice cuál era la de antes y cómo volver a ella; y pone la navegación
   por gestos en vez de los tres botones de fábrica (`cmd overlay enable-exclusive --category
   com.android.internal.systemui.navbar.gestural`), comprobando que Android la tomó (`navigation_mode` 2).
4. Se reinicia (`adb reboot`): al encender sale ERPlora sola. Se entra, se abre el negocio del cliente
   (HUB_APP-F02) y se quita la depuración USB.
Entra: la tablet y la copia firmada por Google Play.
Sale: ERPlora es la pantalla de inicio: Android la abre al encender y la vuelve a abrir cuando la aplicación
se actualiza, sin permisos especiales ni nada en segundo plano; la elección se mantiene tras cada
actualización. ERPlora sigue en la lista de aplicaciones con su icono, y con ella delante la pantalla ya no se
apaga (HUB_APP-F02, paso 6). Con la navegación por gestos, Android deja dentro de las aplicaciones solo la
rayita de gestos, sin la franja de los tres botones ni la barra de tareas. En cualquier dispositivo, ERPlora aparece como una opción más en «Aplicación de
inicio» de los ajustes de Android, sin cambiar la que tenga puesta: al instalarla o actualizarla Android no
pregunta cuál usar; en la tablet preparada la elige el script.
Si falla: el script para y dice qué hacer. Si hay otra copia de ERPlora firmada con otra clave, hay que
desinstalarla primero; con PIN, patrón o deslizar, Android se queda en la pantalla de bloqueo al encender y
el script pide ponerlo en Ninguno; una copia sin el alias encendido (la 1.1.38 o anteriores) no puede ser
pantalla de inicio, y el script para con lo que contestó Android. Si la tablet no admite la navegación por
gestos, el script para al final con lo que contestó Android y lo demás queda hecho: sigue con los tres
botones, y ERPlora los esconde mientras está abierta (Ventana de ERPlora). Con ERPlora como pantalla de inicio, a los
ajustes de Android y a otras aplicaciones se llega desde la barra de notificaciones (el engranaje) y desde
Recientes; para volver al lanzador de Android, la orden que imprime el script
(`cmd package set-home-activity <lanzador>`) o elegirlo en Ajustes › Aplicaciones › Aplicaciones
predeterminadas › Aplicación de inicio. No se arranca con el aviso de arranque del sistema: desde Android 10 una aplicación no puede abrir su ventana desde segundo
plano sin el permiso de mostrarse sobre otras aplicaciones, y la pantalla de inicio es lo que Android abre solo.
Implicados: HUB_APP-F01, HUB_APP-F02, HUB_APP-F27
QA: ninguno
