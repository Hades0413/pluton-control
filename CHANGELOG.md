# Cambios

Lo que cambia en cada versión para quien usa Plutón Control. Formato de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/);
versiones según [SemVer](https://semver.org/lang/es/).

## [0.4.0] - 2026-12-31

### Qué puedes hacer

- **Actuar en GitHub sin abrir el navegador**: fusionar un _pull request_, aprobarlo, pedir cambios, comentarlo, cerrarlo
  o reabrirlo; crear uno desde «Git local», y relanzar o cancelar una ejecución. Cada acción se confirma, se envía una
  sola vez y queda en «Ajustes → Lo hecho en GitHub». Solo se fusiona si GitHub no ve impedimentos, y solo el commit y la
  rama de destino que has visto: si algo cambia mientras tanto, no se envía. En los repositorios con etiqueta «trabajo» o
  «cliente» viene apagado; se activa en «Ajustes → Etiquetas y exclusiones».
- **Arranca antes y ocupa menos memoria**: la letra se buscaba dos veces por cada tamaño, y la memoria libre se devuelve
  antes al sistema.
- **Un solo token para todo**: uno clásico vale para tu usuario y tus organizaciones, y tras conectarlo se ofrecen las
  demás cuentas a las que llega. Los de solo lectura siguen valiendo, para solo mirar.
- **Menú ordenado por grupos**: «En GitHub», «En tu equipo» y «Seguimiento». Si ya lo habías ordenado a tu gusto se
  respeta, y en Ajustes se puede volver al orden de fábrica. Ctrl+1…9 sigue el orden nuevo.
- «Ajustes», la barra de «Git local» y los menús de cada commit y repositorio, agrupados por lo que se quiere hacer.
- **Ver un commit entero sin salir de la aplicación**: desde «Últimos cambios», el grafo, un _pull request_ o
  «Git local», con el árbol de archivos, las diferencias en dos columnas o una, buscar dentro del código y pasar al
  commit anterior o siguiente. «Ver en GitHub» sigue estando.
- **«Git local» por grupos**: los repositorios de un mismo proyecto (back, front, móvil…) se ven juntos. El grupo sale
  del nombre y de la carpeta, y se puede cambiar. Con uno abierto se salta a sus hermanos con un clic o Alt+1…9, y
  «Traer todos» mira qué hay nuevo en todo el grupo.
- Ramas ordenadas por carpetas (`feature/…`), «Limpiar ramas» para las que ya no hacen falta y «solo las cercanas»
  para ver en el historial únicamente lo que rodea a la tuya.
- **Antes de pedir una fusión**: qué commits y archivos lleva la rama, si chocará y con qué. Desde ahí se actualiza la
  rama con la principal o se abre la petición en GitHub ya rellena.
- Guardar y subir en un paso, añadir coautores, usar la plantilla de commit del repositorio y crear uno nuevo.
- Abrir el repositorio o un archivo en tu editor o en la terminal.
- Comparar imágenes (lado a lado, con cortina o superpuestas), ignorar los cambios que solo son de espacios y ver
  varios commits seguidos juntos.
- **Los datos se actualizan bastante antes** tras tener la aplicación cerrada: se leen varios repositorios a la vez,
  primero los activos, y la cabecera dice cuánto falta en lugar de «hace 7 horas».
- Mirar si hay novedades en un repositorio lanza menos veces `git`, y agrupar o quitar uno no vuelve a leer los demás.
- **«Poner al día»**: trae lo nuevo de todos los repositorios que ves y avanza su rama, solo si no tienes nada propio de
  por medio. De los demás dice por qué no los ha tocado.
- **Buscar en el código de los commits**: escribe un texto en el buscador del historial y pulsa «Buscar en el código»
  para ver qué commits lo añadieron o lo quitaron.
- **Parches**: guardar un commit como archivo y aplicar uno que te pasen. Si no encaja, o falla a medias, todo queda como
  estaba.
- «Git local» más claro: un solo botón «Añadir», más sitio para buscar y toda la fila abre el repositorio. «Guía» y
  «Ajustes» bajan al pie del menú.

### Seguridad

- **La revisión de seguridad encuentra más**: contraseñas escritas a mano, datos metidos en consultas SQL u órdenes,
  HTML sin limpiar, comprobación de certificados apagada, ajustes abiertos, cifrado débil, contenedores con demasiado
  poder y flujos que ejecutan texto de cualquiera. Son avisos: no impiden subir, y `pluton:ignore` en la línea calla uno
  ya revisado.
- **Claves que ya se subieron**: a petición, busca también en el historial que ya está en el remoto.
- **«Revisar seguridad»** mira de una vez todos los repositorios de «Git local» y dice por cuál empezar. Todo en tu
  equipo, sin red. Cada fila recuerda sus riesgos, y el resumen se puede copiar: lleva nombres y números, nunca lo
  encontrado.
- Los flujos de GitHub se revisan aunque su nombre parezca de pruebas.
- Las dependencias de Flutter y Dart (`pubspec.lock`) también se comprueban.
- Las peticiones a GitHub se cuentan una a una y nunca pasan de su límite por minuto.
- Una imagen descomunal ya no se intenta pintar, y la plantilla de commit de un repositorio no puede enseñar
  credenciales ni archivos de fuera.

### Corregido

- Los buscadores ya no enseñan dos aspas para borrar.
- En el historial, las etiquetas de rama ya no tapan el mensaje, y el mensaje completo no abre un aviso enorme.
- Los nombres de quienes firman un commit ya no salen tapados como si fueran datos delicados.

### Más ligera

- La primera pantalla y los paneles ya no esperan 300 ms entre una pieza y la siguiente.
- Usa menos memoria: la que sobra vuelve antes al sistema.

## [0.3.0] - 2026-12-30

### Qué puedes hacer

- **Git local**: trabajar con los repositorios de tu equipo sin salir de la aplicación. Usa el `git` instalado, con tu
  configuración, tu firma, tus _hooks_ y tus credenciales.
  - Ver los cambios, en una o dos columnas; preparar archivos, bloques o líneas sueltas; hacer commit, corregir el
    último o deshacerlo.
  - Crear, cambiar, renombrar, mezclar, recolocar y borrar ramas; etiquetas; llevar un commit a otra rama o revertirlo.
  - Traer, bajar y subir, siempre al pulsar un botón. Con el agente SSH sin claves avisa antes de conectar.
  - Guardar cambios aparte, arreglar conflictos trozo a trozo viendo cómo quedará el archivo, y cancelar una mezcla a
    medias. Antes de mezclar se avisa de qué archivos chocarán.
  - Deshacer y rehacer (Ctrl+Z) lo último hecho desde la aplicación, mientras el repositorio siga igual.
  - _Rebase_ interactivo: ordenar, unir, quitar commits y cambiar su mensaje.
  - Arrastrar una rama sobre otra para mezclarla o recolocarla, unirla como un solo commit u ocultarla del historial.
  - Comparar dos commits o ramas, llevar varios commits a la vez, recuperar commits perdidos y restaurar un archivo.
  - Tener varias ramas abiertas en carpetas distintas (_worktrees_), ignorar archivos y borrar ramas del remoto.
  - Atajos de teclado y menú con el botón derecho en ramas, commits y archivos.
  - Historial con su grafo, historia de un archivo y quién escribió cada línea.
  - Añadir repositorios buscándolos en una carpeta o clonando los de GitHub que ya ves.
  - **Revisión de seguridad** antes de subir: busca en tu equipo claves y archivos delicados en los commits sin subir
    (también los que borraste en otro commit) y flujos de GitHub Actions de riesgo. Si hay una clave, la subida se para y
    se explica cómo quitarla. A petición, comprueba si tus dependencias tienen vulnerabilidades publicadas y qué versión
    las arregla (npm, Rust, Python, Go, PHP, Ruby y .NET).
  - Descartar deja una copia en lo guardado aparte, y antes de un commit se avisa si parece llevar una clave.
- Menos memoria: la ventana se dibuja sin la tarjeta gráfica, que aquí no aportaba nada (de 344 a 190 MB en las
  pruebas), y con NVIDIA ya no se cargan sus bibliotecas (unos 40 MB menos). Con `PLUTON_GPU=1` se usa como antes.
- Menos trabajo de fondo: cada sincronización lee solo la CI que decide algo, no vuelve a escribir en disco lo que llega
  igual y rehace la foto de «Tendencias» de vez en cuando. En «Git local», mirar si hay novedades y abrir un archivo ya
  no recorren el repositorio entero.
- Cambiar de pantalla es bastante más rápido: se prepara al acercar el ratón a su enlace y ya no pasa por «Cargando…».
  «Hoy» aparece entera de una vez, sin que la lista se mueva. Con Ctrl+1…9 se va a cada pantalla por su orden.
- Buscar en «Hoy» por repositorio, texto o paquete (Ctrl+F) y acotar a lo crítico o a una etiqueta.
- Guardar los filtros de «Hoy» y «Repos» como vistas, renombrarlas y borrarlas; vienen hechas «Solo críticos»,
  «Clientes» y «Sin vigilar».
- Se recuerdan el propietario elegido, el tamaño de página, «Mostrar explicaciones», la pantalla de inicio y qué
  secciones se ven y en qué orden.
- Si instalaste el `.deb`: descargar la versión nueva desde la aplicación, comprobada con su SHA-256, y abrirla con el
  instalador del sistema. Nada se descarga solo.
- Paleta de comandos (Ctrl+K): ir a una pantalla o a un repositorio, aplicar una vista, actualizar y cambiar de
  propietario o de tema.
- «Tendencias»: la evolución diaria de alertas, PR abiertos y ramas principales en rojo, con tabla equivalente. Se
  guarda solo en tu equipo y solo números.
- Temas propios en `themes/`, con comprobación de contraste; exportar el actual e importar uno.
- «Mi PC» (apagado por defecto): discos, memoria, tiempo encendido, reinicio y actualizaciones pendientes, solo para
  mirar.
- Ver en **Repos → Buenas prácticas** qué cumple cada repositorio y qué no, con el porqué y cómo arreglarlo: búsqueda
  de secretos, alertas y archivo de Dependabot, rama principal protegida, flujos con acciones fijadas y permisos
  mínimos, CI, licencia, README, SECURITY y más. Lo que no se puede saber o no aplica se dice aparte y no cuenta. Cada
  regla se puede cambiar de nivel o apagar, y se ofrece el `dependabot.yml` que falta para copiarlo.
- Llevar en **Caducidades** las fechas de tus tokens conectados y las que apuntes (dominios, certificados, claves), con
  aviso previo en «Hoy» y en el escritorio, y exportarlas a `.ics`. No guarda claves: rechaza lo que parece una.
- Revisar en **Repos → Limpieza** qué repositorios quizá convenga archivar y por qué. Solo es una sugerencia, con
  enlace a GitHub; puedes decir «Conservar».
- Ver en **CI/CD → Ramas** el grafo de un repositorio: ramas y versiones con su color, los cambios recientes, dónde se
  separó y se unió cada una, cuánto va por delante o por detrás de la principal y en qué cambio empezó el fallo. Se
  puede buscar por mensaje, autor o código.
- Abrir un cambio o un PR y ver sus archivos y las líneas añadidas y quitadas, con las claves tapadas. Los archivos que
  suelen guardar claves no se enseñan.
- **Pull requests**: todos los abiertos de todos tus repositorios, agrupados por lo que toca hacer (listos, con la CI
  rota, en marcha, borradores). Los automáticos del mismo paquete van juntos.
- **Guía**: cómo se usa cada pantalla, cómo funciona, privacidad, atajos, vocabulario y qué hacer si algo falla.
- La ficha de un repositorio enseña su descripción, lenguajes, licencia, última versión, últimos cambios y quién
  contribuye. Se pide solo al abrirla.
- Abrir una ejecución y ver el commit, el PR, los avisos de GitHub, de qué trabajos depende cada uno, el archivo del
  flujo con las claves tapadas y desde qué ejecución falla. Si el flujo no llegó a empezar, dice en qué línea está mal
  escrito, cuando se ve en el archivo.
- `pluton audit` y `pluton expirations` (`--ics RUTA`), con `--json` y `--offline`.

### Cambios

- «Hoy» dice qué clave se ha filtrado y en qué archivo y línea, y distingue «sin conexión», «GitHub va lento» y «falta
  un dato» en vez de llamarlo todo falta de red.
- CI/CD se reparte en **Ejecuciones**, **Ramas** y **Despliegues**, con buscador y filtros, y cada ejecución enseña el
  título de su commit o PR.
- Con la ventana 5 minutos oculta en la bandeja se libera su memoria. Al abrirla vuelve a donde estaba; los avisos y la
  sincronización siguen. Se queda como está si hay algo a medias.
- Las pantallas aprovechan todo el ancho, con columnas, botones y campos alineados, y se adaptan desde un móvil hasta una
  ventana de 2560 px.
- Los detalles de alertas, claves, PR y ejecuciones empiezan por su estado, los datos clave y qué hacer.
- Las descripciones de PR y alertas se ven con su formato (títulos, listas, tablas, código). No cargan imágenes y solo se
  abren enlaces de GitHub.
- Las fechas de hace más de un día se dicen («26 dic, hace 3 días») en vez de «ayer» o «el mes pasado».
- «Tendencias», «Caducidades» y «Mi PC», con las cifras a la vista; CI/CD empieza por cuántos flujos fallan, están en
  marcha o van bien.
- Menos consumo con la ventana oculta: se consulta a GitHub con menos frecuencia (cada 5 a 15 minutos en los repositorios
  con actividad) y la ventana no trabaja hasta que vuelve a verse, que se pone al día en el acto. Un aviso puede tardar
  unos minutos más.
- Mientras se sincroniza, la pantalla se rehace como mucho cada 10 segundos en vez de con cada tanda.
- La auditoría lee los archivos y la rama principal de cada repositorio una vez al día, poco a poco. Usa los permisos
  de lectura que ya se pedían (Contents y Metadata): no hay que cambiar el token.

- Cuando falta un dato, la barra dice cuál, de quién, desde cuándo es lo que ves y cuándo se reintenta, con un botón
  «Reintentar». Solo alarma si tienes que hacer algo.
- Los campos de búsqueda tienen botón para borrarlos y los textos largos ya no se salen de su botón.

### Arreglos

- Una conexión cortada, por ejemplo al volver de la suspensión, se reintenta en el acto en vez de dar el dato por
  perdido durante minutos.
- Los nombres de rama de Dependabot para npm ya no salen tapados como si fueran una clave.
- Al volver de la bandeja ya no sale «Datos antiguos» solo porque muchos repositorios tocaban a la vez.
- Las duraciones imposibles («2160 h») de ejecuciones antiguas ya no salen.
- El consejo para las claves de Firebase ya no pide revocarlas sin más: explica cuándo son públicas por diseño.
- Conectar de nuevo un propietario que cambió de nombre ya no deja el token antiguo en el llavero. Si otra cuenta se
  queda con ese nombre, al conectarla se quita la que lo tenía: vuelve al conectarla con el suyo.
- Interrumpir el alta de una cuenta ya no puede dejar un token sin cuenta.
- La lista de cuentas no enseña propietarios excluidos y sus enlaces no se abren.
- El foco no se pierde si una ejecución termina con su detalle abierto.
- El icono de la bandeja aparece aunque el bus de la sesión tarde en responder.
- La aplicación sabe de verdad si está sincronizando y avisa cuando «Actualizar ahora» se ignora por repetido.

## [0.2.0] - 2026-12-29

### Qué puedes hacer

- Recibir **avisos del escritorio** de lo que aparece nuevo: secreto filtrado, alerta crítica, rama principal que se
  rompe, despliegue fallido y token por caducar o rechazado. Llegan agrupados, con un horario de silencio opcional, y
  cada clase se puede apagar. Vienen activados y sin nombres de repositorio; el primer llenado no avisa de nada.
- **Posponer** un elemento de «Hoy», o lo de un repositorio, 1 día, 1 semana o 1 mes, u ocultarlo hasta que cambie
  (los secretos filtrados no se ocultan sin fecha). Es solo local, se deshace y se recupera desde «Hoy».
- **Etiquetar y excluir** propietarios y repositorios desde la aplicación; se escribe en `labels.toml` conservando tus
  comentarios, y lo excluido se borra al momento.
- `pluton today --all` incluye lo pospuesto.
- Preguntar a un **asistente de IA de solo lectura** con tu clave (Anthropic o un servidor compatible con OpenAI,
  también en tu equipo): explicar un elemento, resumir cómo están tus repositorios o preguntar. Viene apagado; enseña
  la primera vez a cada destino lo que va a enviar, deja fuera los repositorios privados y de clientes salvo que los
  añadas y tiene tope de tokens. Lo que se tapa dentro de textos de terceros va por reglas y puede no ser todo.
- Escribir una **nota semanal** en Markdown («Estado de mis repos») en la carpeta que elijas, a mano o cada semana. Las
  notas ya escritas conservan lo que excluyas después.
- **Conectar con GitHub** con una GitHub App de solo lectura en vez de crear tokens (necesita registrar la aplicación:
  `docs/github-app.md`).

### Diseño nuevo

- **Hoy** empieza por lo primero que conviene hacer: hasta tres acciones en orden, cada una con su porqué.
- **Repos** dice en cada fila qué le pasa al repositorio y por qué, con filtros rápidos y su recuento.
- **CI/CD** agrupa los fallos por repositorio, separa los de Dependabot y traduce la jerga; avisa de lo que lleva
  demasiado tiempo en cola.
- El estado de los datos está en un solo sitio, explica por qué son antiguos y permite actualizar al momento.
- Ayuda breve para los términos (CI, runner, Dependabot, token…), con teclado y pantalla táctil.
- Menú lateral con iconos, que pasa abajo en ventanas estrechas; se adapta desde 360 px.

### Cambios

- Un token que GitHub rechaza aparece en «Hoy».
- La aplicación ya no se conecta **solo** a GitHub si activas el asistente: entonces envía lo que pides al proveedor
  que elijas. Con él apagado, igual que antes.

## [0.1.0] - 2026-12-28

Primera versión, para Ubuntu 24.04 (x86-64).

### Qué puedes hacer

- Ver en **Hoy** lo que necesita tu atención, por orden: secretos expuestos, alertas críticas, CI rota en la rama
  principal, despliegues fallidos, alertas altas, PR en verde y tokens a punto de caducar.
- Revisar la salud de cada repositorio (alertas de Dependabot y de secretos, PR abiertos, CI) y filtrar la lista.
- Seguir las ejecuciones de GitHub Actions, sus trabajos, pasos y registros, y los despliegues.
- Abrir el detalle de cada elemento sin salir de la aplicación: la versión que arregla una alerta y si la dependencia
  es directa o transitiva; de un secreto, la ficha de la alerta y el fragmento del archivo donde está; si un PR se
  puede fusionar y por qué no, su CI de Actions y sus archivos. Con el teclado: flechas para recorrer, Esc para cerrar.
- Ver el código alrededor de un secreto filtrado, con su commit, sin ir al navegador. El archivo se descarga y la
  clave se tapa antes de llegar a la ventana; no se guarda. Lo demás que parece una credencial también se tapa, por
  reglas que pueden no reconocerlo todo.
- Saber desde cuándo está rota la rama principal (o cuándo falló por última vez, si no se sabe) y cuánto lleva abierto
  un PR.
- Recorrer las listas largas por páginas de 25, 50 o 100.
- Conectar varias cuentas u organizaciones, cada una con su token de solo lectura, guardado en el llavero del sistema.
- Ver un solo propietario desde la cabecera, u ocultar los que no quieras: dejan de verse y de consultarse, y conservan
  cuenta y token.
- Enterarte de que hay una versión nueva, con sus novedades y el enlace a la publicación. Se pregunta a GitHub sin
  token, como mucho una vez al día, y se puede apagar.
- Abrir sin red: se muestran los últimos datos guardados, con su antigüedad.
- Tener un icono en la bandeja del sistema con el estado general, y arrancar con la sesión si lo activas.
- Elegir tema (hades, claro, oscuro o el del sistema), letra, densidad e idioma.
- Etiquetar y excluir propietarios o repositorios en `labels.toml`; lo excluido no se consulta ni se muestra.
- Usar lo mismo desde la terminal con `pluton` (`today`, `repos`, `ci`, `account`; con `--json` y `--offline`).

### Límites

- Solo lee: no puede fusionar, relanzar ni cambiar nada en GitHub.
- Sin actualizaciones automáticas: solo se avisa; se actualiza instalando el paquete nuevo.
- El estado de CI de un PR sale solo de GitHub Actions; otras comprobaciones no cuentan.
- Las descripciones largas y las listas de archivos o de ubicaciones pueden ir recortadas: se indica.
