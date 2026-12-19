# WORKFLOW — La aplicación instalada · Salidas y actualización

Prefijo: HUB_APP

## Flujos

### HUB_APP-F27 Arrancar con el ordenador
Estado: hecho
Actor: propietario, administrador, responsable, empleado
Pantalla: Hub: Ajustes › General
Pasos:
1. En un ordenador (no en Android), en **Ajustes › General** del Hub, dentro de «Este dispositivo», aparece
   «Arrancar al iniciar sesión»; está **apagado** de fábrica.
2. Al activarlo, la aplicación lo registra en el sistema (macOS, agente de arranque; Windows, clave de
   registro; Linux, carpeta de autoarranque) y vuelve a leer qué dice el sistema.
3. La pantalla enseña lo que el sistema respondió, no lo que se pidió.
Entra: activar o desactivar.
Sale: la entrada del sistema; la aplicación no guarda estado propio.
Si falla: un fallo al registrar se propaga y la pantalla dice «No se pudo cambiar el ajuste de arranque al
iniciar sesión». En Android la orden rechaza a propósito y el control no se pinta: allí lo que arranca con
la tablet es la pantalla de inicio, y en una tablet que preparamos lo es ERPlora (HUB_APP-F35). Arrancar con el
ordenador es para que siempre haya un puesto que saque la cola; abrir el equipo no garantiza que haya
sesión iniciada en el hub.
Implicados: BASE-F120 (ERPlora/hub), HUB_APP-F35
QA: ninguno

### HUB_APP-F28 Botón Atrás de Android
Estado: hecho
Actor: empleado
Pantalla: Ventana de ERPlora
Pasos:
1. La página toma el botón Atrás del sistema.
2. Cierra primero lo de encima: un diálogo, una hoja, el menú lateral o lo que el módulo abierto declare;
   uno que no se puede cerrar retiene la pulsación.
3. Sin nada abierto y con historial, retrocede; sin historial, manda la aplicación al fondo (no la cierra
   ni la mata).
4. En una página que no toma el botón (la de entrar de erplora.com), Atrás retrocede en el
   historial de la ventana y, sin historial, la aplicación pasa al fondo igual: Android no la cierra, como
   hace desde la versión 12 con la pantalla principal de cualquier aplicación.
Entra: la pulsación.
Sale: la aplicación en segundo plano.
Si falla: una aplicación más antigua que la orden devuelve el botón a Tauri, que sale por sí misma. Una página
que no es el negocio enlazado no puede mandar la aplicación al fondo: recibe `not_the_linked_hub`
(HUB_APP-F10, erplora-old/hub#2642).
Si la ventana está en algo que no es una página web (una foto abierta en su dirección `blob:`), Atrás vuelve a la
página de antes; un mensaje que mande esa dirección se descarta y la aplicación sigue abierta.
Implicados: HUB_SHELL-F15
QA: ninguno

### HUB_APP-F29 Abrir un enlace fuera de la aplicación
Estado: hecho
Actor: administrador, responsable
Pantalla: ninguna
Pasos:
1. Un botón que cobra o lleva a la cuenta (comprar un módulo, planes, portal de facturación) o el que
   coteja un registro de VeriFactu en la AEAT pide abrir una dirección. En la
   copia de Play los controles de comprar o cambiar de plan no se pintan (`upgrade-plan-link.ts:74-76`); la
   salida al navegador desde Play no la vigila la aplicación (hub#1918).
2. La aplicación comprueba la dirección y la entrega al **navegador del sistema** (no a una pestaña
   propia): la caja se queda como estaba mientras se paga.
3. La persona vuelve a la aplicación, que sigue donde estaba.
Entra: una dirección https de erplora.com o de un negocio, la de pago `checkout.stripe.com` (solo ese host),
la del cotejo del QR de la AEAT (`/wlpl/TIKE-CONT/ValidarQR`, solo esa ruta, en
`www2.agenciatributaria.gob.es` o en la sede de pruebas `prewww2.aeat.es`, sin puerto), o http a un bucle
local de desarrollo. Abrir el cotejo no envía nada a la AEAT.
Sale: el navegador abierto; nada guardado.
Si falla: una dirección que no es de las anteriores, con usuario o contraseña, o de otro esquema
(`file:`, `javascript:`) se rechaza (`external_url_refused`); sin navegador instalado, o que dice que no
(`external_url_unavailable`). La página convierte ambos en un aviso: un botón que no hace nada es el
defecto que esto evita. Desde un navegador normal es una pestaña nueva.
Implicados: HUB_SHELL-F16, HUB_SHELL-F48, HUB_SHELL-F129, VERIFACTU-F18
QA: qa-hub-android Fase 4

### HUB_APP-F30 Guardar una descarga
Estado: parcial — iOS la rechaza y Android 9 o anterior no tiene dónde guardar (la frase de la pantalla habla de «un móvil o una tablet» en general)
Actor: administrador, responsable
Pantalla: ninguna
Pasos:
1. Desde Archivos, una copia de seguridad o una factura en PDF, la persona pulsa descargar.
2. La página tiene los bytes y se los da a la aplicación con un nombre.
3. **Ordenador**: el nombre lo pone la página (saneado) y la carpeta Descargas del usuario la decide la aplicación; si ya existe, el nombre pasa a
   `nombre (2).ext` (hasta 999; nunca pisa un fichero). **Android 10 o posterior**: se publica en la
   colección pública de Descargas (si el nombre está ocupado, Android añade su propio número); se enseña
   «Download/<nombre>».
4. La pantalla enseña «Guardado en {ruta}»: dentro de la aplicación no hay barra de descargas ni aviso.
Entra: nombre y contenido (en base64).
Sale: el fichero; la ruta que se enseña.
Si falla: un nombre con separadores, `:` (flujos alternativos de Windows), caracteres de control, solo
puntos o de más de 255 bytes se rechaza (`download_refused`) en vez de recortarse. Sin carpeta de
descargas alcanzable: «Esta app no puede guardar archivos en un móvil o una tablet. Abre tu negocio en un
navegador para descargarlo.»; cualquier otro fallo, «No se ha podido descargar el archivo.».
Implicados: HUB_SHELL-F126, HUB_SHELL-F132, HUB_SHELL-F173
QA: ninguno

### HUB_APP-F31 Saber que hay una versión nueva y actualizar
Estado: parcial — solo avisa la copia de Google Play, y su actualización desde la aplicación aún no se ha comprobado en una tableta con la copia instalada desde Google Play; las copias del ordenador y la de Microsoft Store no avisan
Actor: propietario, administrador
Pantalla: Hub: la campana (BASE-F139)
Pasos:
1. En la copia de Google Play, al arrancar, al volver a primer plano y cada 6 horas, la página pregunta a la
   aplicación si hay una versión nueva (`erplora_play_update`), y la aplicación se lo pregunta a Google Play con su
   función de actualizaciones desde la aplicación, en modo flexible. No compara con nada nuestro: contesta Google.
2. Si la hay y quien está conectado administra el negocio, la campana del Hub enseña «Nueva versión de ERPlora:
   {versión}» con el botón «Actualizar». Llega como un aviso nuevo, salvo mientras se cobra, y se queda en la campana.
3. Al pulsarlo (`erplora_play_update_start`), Google Play enseña su propia ventana. Si la persona acepta, la versión
   nueva se descarga en segundo plano y se puede seguir cobrando; el aviso pasa a «Descargando ERPlora {versión}»,
   sin botón, y la página vuelve a preguntar cada 30 segundos hasta que termina.
4. Con la descarga terminada llega un aviso nuevo, «ERPlora {versión} está lista para instalarse», con el botón
   «Reiniciar». La aplicación solo se reinicia cuando la persona lo pulsa (`erplora_play_update_restart`), nunca sola
   ni en mitad de una venta: Google Play instala la versión y abre la aplicación otra vez en ella. Si nadie lo pulsa,
   el aviso se queda, y cada vez que la aplicación vuelve a primer plano se pregunta otra vez, como recomienda Google.
5. Las copias del ordenador (instalador de erplora.com) y la de Microsoft Store no avisan: la página no compara la
   versión instalada con la publicada. La del ordenador se actualiza descargando el instalador nuevo de erplora.com
   (SAAS_PUBLIC-F33, SAAS_PUBLIC-F34); la de la Store, desde la tienda.
Entra: lo que dice Google Play de la copia instalada (si hay versión nueva, su número y cómo va la descarga).
Sale: la versión nueva instalada por Google Play al reiniciar. La aplicación no descarga nada por su cuenta:
Google Play no deja que una aplicación suya se actualice fuera de Play.
Si falla: sin Google Play, sin cuenta de Google en la tableta o si Google no contesta: no se enseña nada, ni alarma
ni «estás al día». Si Google Play no abre su ventana o no instala la descarga, la orden contesta
`play_update_failed` y la página lo dice: «Google Play no ha podido actualizar ERPlora. Inténtalo más tarde.». Si la
persona cierra la ventana de Google Play sin aceptar, el aviso sigue ofreciendo la versión. El modo inmediato de
Google Play (pantalla completa hasta que instala) no se usa: cortaría una venta; una versión que Google Play solo
ofreciera así no se anuncia. Las órdenes son del negocio enlazado (`not_the_linked_hub` para cualquier otra página)
y, fuera de la copia de Google Play, no le preguntan nada: la consulta dice que no hay versión nueva y empezar o
reiniciar contestan `play_update_failed`. La versión se lee del número con que Google Play conoce cada versión
(`mayor*1000000 + menor*1000 + parche`).
Implicados: BASE-F139 (ERPlora/hub), SAAS_PUBLIC-F33, SAAS_PUBLIC-F34
QA: ninguno

### HUB_APP-F38 Compartir un archivo con el menú del sistema
Estado: parcial — sin probar aún en un aparato Android ni en Windows, y el Hub todavía no lo usa: dentro de la aplicación su botón «Compartir» guarda el archivo en Descargas (HUB_APP-F30) hasta que llame a esta orden
Actor: quien cobra y cualquier persona del negocio enlazado que comparte un archivo
Pantalla: el menú de compartir del sistema
Pasos:
1. En una pantalla del Hub que comparte un archivo (el tique en PDF de Ventas, SALE-F44 de `ERPlora/hub`), la
   persona pulsa «Compartir».
2. La página tiene los bytes y se los da a la aplicación con un nombre (`share_file`), por el mismo camino que una
   descarga (HUB_APP-F30). La aplicación lo escribe en su caché con ese nombre, que es el que ve quien lo recibe, y
   borra el del envío anterior: en la caché nunca queda más de un archivo compartido.
3. **Android**: se abre el menú de compartir del sistema con el archivo (WhatsApp, correo, Drive…). Cuando se cierra,
   la orden contesta si la persona eligió dónde (`shared`) o lo cerró sin elegir (`dismissed`), como lo detecta el
   plugin de compartir de Capacitor: el menú es una hoja sobre la aplicación y la aplicación elegida la tapa.
   **Windows**: se abre el menú de compartir de Windows sobre la ventana, con el archivo. Windows 10 no avisa si se
   cierra sin elegir, así que la orden contesta en cuanto el menú se abre (`opened`).
4. Cerrar el menú sin elegir no es un error: la pantalla no dice nada.
Entra: nombre y contenido (en base64).
Sale: el menú abierto con el archivo; cómo se cerró (`shared`, `dismissed` u `opened`).
Si falla: en macOS, Linux o iOS la aplicación no abre ningún menú y contesta `share_unavailable`: la página guarda el
archivo como una descarga (HUB_APP-F30), igual que con una aplicación anterior a esta orden. Un nombre que no es de
un archivo (las mismas reglas que HUB_APP-F30), un contenido que no es base64 o un menú que no se abre contestan
`share_failed: <motivo>`, y la página lo dice. La orden es del negocio enlazado (`not_the_linked_hub` para cualquier
otra página); la orden de Android que abre el menú solo la llama la aplicación, ninguna página.
Implicados: HUB_APP-F30, SALE-F44 (`ERPlora/hub`)
QA: ninguno
