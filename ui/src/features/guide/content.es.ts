/**
 * El manual, en español. Las etiquetas que se ven en la aplicación se piden a sus textos: así la guía no puede llamar a
 * una cosa de otra manera. Cada afirmación sale del código; si cambia una cadencia o una regla, cambia aquí.
 */
import type { TFunction } from 'i18next';
import { PERMISSIONS } from '../accounts/permissions';
import { PRIORITY_GLYPHS, PRIORITY_TONES } from '../today/sections';
import type { Priority } from '../../bindings/Priority';
import type { GuideChrome, GuideSection, Sample } from './types';

const WHY_PERMISSION: Record<(typeof PERMISSIONS)[number], string> = {
  Metadata: 'La lista de repositorios y sus datos básicos.',
  Actions: 'Las ejecuciones de la CI, sus trabajos y sus registros.',
  Contents:
    'Las ramas, los cambios guardados y sus diferencias, el archivo de un flujo y el código que rodea a un secreto.',
  'Pull requests': 'Los pull requests abiertos y si se pueden fusionar.',
  Deployments: 'Qué versión está publicada en cada entorno y si falló.',
  'Dependabot alerts': 'Los fallos conocidos en las librerías que usas.',
  'Secret scanning alerts': 'Las claves o contraseñas que se han quedado escritas en el código.',
};

/** Lo que rodea al texto: buscador e índice. */
export const chrome: GuideChrome = {
  search: 'Buscar en la guía',
  index: 'Apartados de la guía',
  jump: 'Ir a un apartado',
  count: (n) => (n === 1 ? '1 apartado' : `${n} apartados`),
  none: 'Ningún apartado habla de eso. Prueba con otra palabra.',
  reset: 'Ver toda la guía',
  goTo: (name) => `Ir a ${name}`,
};

export default function guide(t: TFunction): GuideSection[] {
  const priority = (key: Priority, text: string): Sample => ({
    glyph: PRIORITY_GLYPHS[key],
    tone: PRIORITY_TONES[key],
    label: t(`priority.${key}`, { count: 2 }),
    text,
  });
  return [
    {
      id: 'start',
      title: 'Primeros pasos',
      blocks: [
        'Plutón Control responde a una pregunta: ¿cómo van mis repositorios? Un repositorio es la carpeta de un proyecto en GitHub, con todo su historial.',
        'Leer lo hace sola. En GitHub solo cambia algo cuando lo pides y lo confirmas: fusionar o responder a un pull request, crearlo, y relanzar o cancelar una ejecución. Lo enviado queda en «Ajustes», en «Lo hecho en GitHub».',
        { heading: 'Conectar una cuenta' },
        {
          steps: [
            'En GitHub, crea un token clásico. El botón «Crear el token en GitHub» ya lleva marcados repo, workflow y read:org.',
            'Ponle caducidad: con él se puede escribir en todo lo que tú puedes. Si tu organización usa SSO, autorízalo para ella.',
            `En Ajustes, pulsa «${t('accounts.connect')}», escribe el propietario y pega el token.`,
            'Los datos van entrando poco a poco, primero los repositorios activos. La primera lectura tarda un par de minutos.',
          ],
        },
        'El mismo token vale para tu usuario y tus organizaciones: al conectar el primero se ofrecen los demás. Si tu instalación lo ofrece, puedes usar «Conectar con GitHub» en vez de crear tokens, pero así solo se lee.',
        { heading: 'Si solo quieres mirar' },
        'Usa un token «fine-grained» por cada usuario u organización, con estos permisos de solo lectura. Con él no se puede actuar en GitHub.',
        { words: PERMISSIONS.map((name) => [name, WHY_PERMISSION[name]] as const) },
        'No hace falta el permiso Administration. Si falta un permiso, lo que dependa de él sale como «Sin permiso», nunca como cero.',
        {
          go: 'settings',
          settings: 'accounts',
          label: `${t('nav.settings')}: ${t('accounts.title')}`,
        },
      ],
    },
    {
      id: 'today',
      title: t('nav.today'),
      blocks: [
        'Todo lo que pide tu atención, de todas tus cuentas, en una sola lista. Lo primero es lo más urgente.',
        {
          samples: [
            priority(
              'leakedSecret',
              'Una clave quedó escrita en el código. Crea otra, ponla donde se usa y revoca la antigua.',
            ),
            priority(
              'criticalAlert',
              'Una librería que usas tiene un fallo grave ya conocido. Suele bastar con actualizarla.',
            ),
            priority(
              'brokenDefaultBranch',
              'La última comprobación de un flujo en la rama principal falló, se quedó sin tiempo o no llegó a arrancar. Arréglalo antes de unir más cambios.',
            ),
            priority(
              'failedDeployment',
              'La última publicación terminada en un entorno falló. Revisa su registro y vuelve a lanzarla.',
            ),
            priority(
              'highAlert',
              'Fallos serios en librerías. No son lo primero, pero se acumulan.',
            ),
            priority(
              'greenPullRequest',
              'Cambios propuestos que no son borrador y cuyas comprobaciones han pasado todas. Esperan que alguien los revise.',
            ),
            priority(
              'token',
              'Un token que GitHub rechaza, está pendiente de aprobar o caduca en menos de 14 días, y las fechas que apuntaste y ya están cerca.',
            ),
          ],
        },
        'Las alertas medias y bajas no salen aquí: se ven en Repos.',
        { heading: 'Cómo leer la pantalla' },
        {
          list: [
            'Los contadores de arriba dicen cuántos avisos hay de cada clase. Púlsalos para ir a su apartado.',
            `«${t('plan.title')}» propone el orden: primero un token rechazado, porque sin él nada se actualiza.`,
            'Pulsa un aviso y se abre al lado (encima, si la ventana es estrecha) con lo que hay que hacer.',
            `«${t('postpone.title')}» aparta un aviso 1 día, 1 semana o 1 mes, u «${t('postpone.untilChange')}» (no para secretos filtrados). Es solo en este equipo: en GitHub no cambia nada. Vuelve al vencer o si empeora.`,
            `«${t('today.search')}» filtra por repositorio, texto o librería, sin distinguir mayúsculas ni tildes.`,
          ],
        },
        { heading: 'El icono de la bandeja' },
        {
          samples: [
            {
              tone: 'danger',
              label: t('tray.status.urgent'),
              text: 'Rojo: hay un secreto filtrado, una alerta crítica o la CI rota en una rama principal.',
            },
            {
              tone: 'warning',
              label: t('tray.status.attention'),
              text: 'Amarillo: queda otro aviso, o los datos son antiguos.',
            },
            {
              tone: 'ok',
              label: t('tray.status.ok'),
              text: 'Verde: nada pendiente y los datos recientes.',
            },
          ],
        },
        { go: 'today' },
      ],
    },
    {
      id: 'repos',
      title: t('nav.repos'),
      blocks: [
        'Cómo está cada repositorio, de un vistazo. Cada fila tiene un veredicto, según lo peor que le pasa.',
        {
          samples: [
            {
              tone: 'danger',
              label: t('verdict.level.critical'),
              text: 'Tiene una clave expuesta o una alerta crítica.',
            },
            {
              tone: 'danger',
              label: t('verdict.level.broken'),
              text: 'La comprobación de su rama principal falla.',
            },
            { tone: 'warning', label: t('verdict.level.high'), text: 'Tiene alertas altas.' },
            {
              tone: 'warning',
              label: t('verdict.level.unwatched'),
              text: 'Dependabot está apagado o GitHub no lo ofrece: aquí no saldrá ningún fallo de sus librerías aunque lo haya.',
            },
            {
              tone: 'neutral',
              label: t('verdict.level.unknown'),
              text: 'Algo no se ha podido leer, por falta de permiso o porque aún no se ha consultado.',
            },
            {
              tone: 'neutral',
              label: t('verdict.level.low'),
              text: 'Solo alertas medias o bajas.',
            },
            { tone: 'ok', label: t('verdict.level.ok'), text: 'No hay nada que hacer.' },
          ],
        },
        `Los filtros rápidos cuentan cuántos hay de cada clase. «${t('views.saveCurrent')}» guarda los filtros puestos con un nombre.`,
        'Al pulsar un repositorio se abre su ficha: qué le pasa, qué tiene pendiente, sus ramas y su información (descripción, lenguajes, licencia, última versión, cambios recientes y quién contribuye). Esa información se pide a GitHub al abrirla; lo que no se pueda leer se dice.',
        { heading: `${t('audit.views.audit')} y ${t('audit.views.cleanup')}` },
        `«${t('audit.views.audit')}» compara cada repositorio con una lista fija de reglas y dice qué falta, por qué importa y cómo arreglarlo. «${t('audit.outcome.unknown')}» y «${t('audit.outcome.notApplicable')}» no cuentan como fallo.`,
        `«${t('audit.views.cleanup')}» propone archivar los repositorios que llevan 3, 6, 12 o 24 meses parados. Archivar se hace en GitHub.`,
        { go: 'repos' },
      ],
    },
    {
      id: 'git',
      title: t('nav.git'),
      blocks: [
        'Aquí trabajas con las carpetas de proyecto que tienes en este equipo: ver qué has cambiado, guardarlo, moverte entre ramas y subirlo o bajarlo, sin escribir órdenes.',
        `Para empezar, pulsa «${t('git.repo.find')}» y elige la carpeta donde guardas tus proyectos, o «${t('git.repo.clone')}» para descargar uno.`,
        { heading: 'El día a día' },
        {
          steps: [
            `Trae lo nuevo con «${t('git.bar.pull')}» antes de ponerte.`,
            `Trabaja en tus archivos. Aparecen en «${t('git.changes.unstaged')}».`,
            `Pulsa «${t('git.changes.stage')}» en los que quieras guardar; en las diferencias puedes preparar solo un bloque.`,
            'Escribe qué has cambiado y pulsa el botón de guardar (o Ctrl + Intro). Eso es un commit.',
            `Envíalo con «${t('git.bar.push')}».`,
          ],
        },
        { heading: 'Ordenar, comparar y recuperar' },
        {
          list: [
            `«${t('git.bar.undo')}» y «${t('git.bar.redo')}» dicen qué van a deshacer (un commit, una mezcla, un cambio de rama…). Si ya está subido, antes se pregunta.`,
            'Arrastra una rama sobre otra, o usa su menú «⋯», para mezclar, unir como un solo cambio o recolocar. Antes se enseña cuántos commits llegan y qué archivos chocarían.',
            `El ojo de cada rama la oculta del historial; «${t('git.refs.solo')}» deja solo esa. «${t('git.history.showAll')}» las devuelve.`,
            'El botón derecho sobre un commit permite ordenar los commits desde ahí (rebase interactivo), compararlo, copiarlo, revertirlo o volver a él. Con Ctrl y clic marcas varios para copiarlos a tu rama.',
            `En los archivos de un commit, «${t('git.detail.restore')}» recupera esa versión.`,
            `En «${t('git.bar.more')}», «${t('git.bar.lost')}» encuentra lo que se quedó sin rama.`,
            `Para saber cuándo entró o salió un código, escríbelo en el buscador del historial y pulsa el botón que aparece debajo. Con el botón derecho, «${t('git.detail.patch')}» lleva un commit a un archivo; «${t('git.bar.applyPatch')}» lo trae, sin guardarlo todavía.`,
          ],
        },
        { heading: 'Grupos y limpieza de ramas' },
        {
          list: [
            `En «${t('git.repo.all')}», los repositorios de un mismo proyecto se ven juntos (back, front, móvil…). Se deduce del nombre y de la carpeta; si no acierta, usa «${t('git.group.move')}» en el menú «⋯» o arrastra la fila. No se mueve nada en el disco.`,
            `Con uno abierto, los demás de su grupo salen arriba para saltar de uno a otro (Alt + 1 a 9). «${t('git.group.fetch')}» mira las novedades de todos, de uno en uno.`,
            `«${t('git.group.update')}» trae lo nuevo de todos y avanza los que no tienen nada tuyo de por medio; de los demás dice por qué los deja.`,
            `«${t('git.prune.open')}» aparece bajo las ramas cuando alguna ya está mezclada o se borró en el remoto. Tú eliges cuáles; «${t('git.bar.undo')}» las recupera una a una mientras la aplicación siga abierta.`,
          ],
        },
        { heading: 'Atajos de trabajo' },
        {
          list: [
            `«${t('git.openIn.button')}» abre el repositorio o un archivo en tu editor o en la terminal (Ctrl + Mayús + A y Ctrl + Ñ).`,
            `La flecha junto al botón de guardar deja puesto «${t('git.commit.modePush')}». Debajo del mensaje puedes añadir «${t('git.coauthors.button')}».`,
            `«${t('git.bar.pr')}» enseña qué llevaría tu rama a la principal y si chocaría, y abre GitHub para confirmarlo.`,
            `«${t('git.history.near')}» deja en el historial solo lo de tu rama y la principal. Marca un tramo seguido de commits para verlos juntos.`,
            `«${t('git.repo.create')}» crea un proyecto vacío desde cero.`,
          ],
        },
        { heading: 'Si algo sale mal' },
        {
          list: [
            `Descartar cambios deja antes una copia en «${t('git.refs.stashes')}».`,
            `«${t('git.bar.undoCommit')}» (en «${t('git.bar.more')}») quita el último commit y deja sus cambios preparados.`,
            'Si dos personas cambiaron lo mismo, sale un aviso arriba: eliges en cada archivo con qué te quedas, o cancelas y todo vuelve a como estaba.',
            'Antes de algo que pueda perder trabajo se pide confirmación.',
          ],
        },
        'La historia no se pregunta a GitHub: los números de «por subir» y «por bajar» son de la última vez que trajiste.',
        { heading: 'Revisión de seguridad' },
        {
          list: [
            `«${t('git.bar.review')}» busca, en este equipo y sin red, claves y archivos delicados en lo que vas a subir, y flujos de GitHub Actions de riesgo. Al subir una rama o una etiqueta se mira lo mismo: si hay una clave, o algo que no se ha podido mirar, la subida se para antes de enviar nada y tú decides.`,
            `Las dependencias solo se comprueban si lo pides (o marcas «${t('git.review.dependencies.always')}»): se envían a GitHub los nombres y versiones de tus paquetes públicos, sin tu cuenta.`,
            `Qué no mira: los mensajes de los commits ni los submódulos. En Python y .NET puede faltar algún aviso, porque GitHub guarda un mismo paquete con varios nombres. No analiza la lógica de tu código, no sustituye a Dependabot ni a una auditoría. Que no salga nada no garantiza que no haya nada.`,
          ],
        },
        { go: 'git' },
      ],
    },
    {
      id: 'ci',
      title: t('nav.ci'),
      blocks: [
        'La CI son las comprobaciones automáticas que se lanzan con cada cambio: compilar, probar, revisar. Cada serie es un flujo, y cada vez que se lanza es una ejecución.',
        { heading: t('ci.views.runs') },
        {
          samples: [
            {
              tone: 'running',
              label: t('ci.running'),
              text: 'Lo que se está ejecutando o espera turno. Se actualiza solo.',
            },
            {
              tone: 'danger',
              label: t('ci.failing'),
              text: 'Tus flujos cuya última ejecución falló. Ábrelos para ver el trabajo y el paso que fallan.',
            },
            {
              tone: 'warning',
              label: t('ci.updates'),
              text: 'Intentos de actualizar librerías que no salieron bien. La librería sigue como estaba.',
            },
            { tone: 'ok', label: t('ci.rest'), text: 'Flujos que van bien.' },
            {
              tone: 'warning',
              label: t('ci.longRunning'),
              text: 'Lleva demasiado rato: puede estar atascada.',
            },
          ],
        },
        'Si una ejecución lleva 15 minutos o más en cola o esperando aprobación, se avisa: puede que no haya un equipo libre para ella, o que alguien tenga que aprobarla en GitHub.',
        'Al abrir una ejecución se ven sus trabajos, los avisos de lo que falló, el archivo del flujo y el registro del paso. Con «' +
          t('ci.history.title') +
          '» se compara con las anteriores.',
        { heading: t('ci.views.branches') },
        'El grafo dibuja la historia de un repositorio: la rama principal y las que salen de ella, con sus cambios, sus versiones y el estado de la CI de cada uno. En el panel de ramas puedes pulsar una para resaltarla. Si la CI de una rama empezó a fallar, una frase arriba lo dice y te lleva al cambio. Puedes buscar un cambio por mensaje, autor o código, y abrirlo para ver qué archivos tocó y sus diferencias. Las de los archivos que suelen guardar claves no se enseñan.',
        { heading: t('ci.views.deployments') },
        'Qué versión está publicada en cada entorno (por ejemplo, producción) y si la última publicación salió bien.',
        { go: 'ci' },
      ],
    },
    {
      id: 'pulls',
      title: t('nav.pulls'),
      blocks: [
        'Un pull request (PR) es un cambio propuesto que espera a que alguien lo revise y lo una al código. Aquí están todos los abiertos, de todos tus repositorios, agrupados según lo que toca hacer.',
        {
          samples: (
            [
              [
                'ready',
                'ok',
                'Las comprobaciones pasan y no es un borrador. GitHub aún puede pedir una revisión.',
              ],
              [
                'failing',
                'danger',
                'Alguna comprobación ha fallado: hay que arreglarla antes de fusionar.',
              ],
              ['running', 'running', 'Las comprobaciones no han terminado.'],
              ['draft', 'neutral', 'Quien lo abrió todavía lo está preparando.'],
              ['noCi', 'neutral', 'No consta ninguna comprobación con resultado.'],
            ] as const
          ).map(([group, tone, text]) => ({ tone, label: t(`pulls.group.${group}`), text })),
        },
        `Puedes ver todos, solo los de «${t('pulls.people')}» o solo los «${t('pulls.bots')}» (de un programa como Dependabot), elegir un repositorio o buscar por título, número, autor o repositorio. Los automáticos que actualizan la misma librería se agrupan y dicen en cuántos repositorios están.`,
        'Que las comprobaciones pasen no quiere decir que se pueda fusionar; al abrir el PR se ve lo que dice GitHub (conflictos, si la protección de la rama lo impide, si le faltan cambios de la rama principal) y los archivos que cambia, con sus diferencias.',
        { heading: 'Fusionar y responder' },
        {
          words: [
            [
              t('remote.merge.open'),
              'Solo se puede si GitHub no ve impedimentos. Eliges cómo, y entra justo el commit que has visto: si la rama cambia antes, no se hace nada.',
            ],
            [
              t('remote.answer.open'),
              'Aprobar, pedir cambios o comentar. No se puede aprobar uno propio.',
            ],
            [
              t('remote.close.open'),
              'Se cierra sin fusionar. La rama se queda y se puede reabrir.',
            ],
          ],
        },
        'Cada acción se envía una sola vez. Si GitHub no contesta, se dice que no se sabe si se hizo: compruébalo allí antes de repetirla.',
        { go: 'pulls' },
      ],
    },
    {
      id: 'calendar',
      title: t('nav.calendar'),
      blocks: [
        'Fechas en las que algo deja de funcionar: los tokens conectados y lo que apuntes (dominios, certificados, claves).',
        {
          samples: [
            {
              tone: 'danger',
              label: t('calendar.group.expired'),
              text: 'Ya pasó la fecha. Renuévalo y actualiza la fecha.',
            },
            {
              tone: 'warning',
              label: t('calendar.group.soon'),
              text: 'Falta poco: dentro de los días de aviso que pusiste (14 si no pusiste otros).',
            },
            { tone: 'neutral', label: t('calendar.group.later'), text: 'Todavía hay margen.' },
          ],
        },
        'Apunta la fecha, nunca la clave: la aplicación rechaza los textos que parecen una, pero no puede reconocerlas todas.',
        `Con «${t('calendar.export.button')}» te llevas una copia a tu calendario.`,
        { go: 'calendar' },
      ],
    },
    {
      id: 'trends',
      title: t('nav.trends'),
      blocks: [
        'Cómo cambia todo con los días: alertas por gravedad, PR abiertos y repositorios con la rama principal en rojo, sumando todos los propietarios visibles.',
        {
          list: [
            'Se guarda una foto al día, solo números y solo en este equipo, con la aplicación abierta y datos de las últimas 24 horas. Se conservan 400 días.',
            'Un día sin foto se ve como un hueco, no como cero.',
            'Si cambian las exclusiones, los propietarios ocultos o las cuentas, ese día se marca: no compares a través de la marca.',
            'En cada gráfico, una bajada en alertas o en ramas rotas es buena noticia.',
          ],
        },
        { go: 'trends' },
      ],
    },
    {
      id: 'assistant',
      title: t('nav.assistant'),
      blocks: [
        'Opcional y apagado de fábrica. Explica en lenguaje corriente una alerta, un PR o un fallo de CI y contesta preguntas sobre tus repositorios. Usa tu clave con el proveedor que elijas, que puede cobrarte.',
        'Solo contesta: no cambia nada ni abre enlaces. Puede equivocarse: compruébalo antes de actuar.',
        'No envía nada solo. La primera vez que se envía a un destino, tienes que ver antes, tal cual, lo que va a salir.',
        { go: 'assistant' },
        {
          go: 'settings',
          settings: 'assistant',
          label: `${t('nav.settings')}: ${t('assistant.title')}`,
        },
      ],
    },
    {
      id: 'pc',
      title: t('nav.pc'),
      blocks: [
        'Opcional y apagado de fábrica. Enseña los discos locales, la memoria, el tiempo encendido, si hace falta reiniciar y el aviso de actualizaciones de Ubuntu.',
        'Solo lee mientras ves la pantalla, sin ser administrador y sin ejecutar programas. No va al asistente ni a la nota semanal.',
        { go: 'pc' },
        { go: 'settings', settings: 'mypc', label: `${t('nav.settings')}: ${t('pc.title')}` },
      ],
    },
    {
      id: 'settings',
      title: t('nav.settings'),
      blocks: [
        {
          words: [
            [
              t('accounts.title'),
              'Conectar, ocultar o desconectar cuentas. Ocultar un propietario deja de enseñarlo y de consultarlo, pero conserva su token.',
            ],
            [
              t('rules.title'),
              'Poner «trabajo» o «cliente», o excluir. Excluir borra lo guardado y deja de pedirlo a GitHub.',
            ],
            [t('noticeSettings.title'), 'De qué te avisa el escritorio y en qué horario calla.'],
            [t('note.title'), 'Un resumen por semana en un archivo de la carpeta que elijas.'],
            [t('preferences.title'), 'Tema, idioma, densidad, tamaño de letra y fuentes.'],
            [t('menu.title'), 'Qué secciones se ven, en qué orden y por cuál se empieza.'],
            [t('startup.title'), 'Arrancar al iniciar sesión y quedarse en la bandeja.'],
            [t('sync.title'), 'Cuándo respondió bien cada fuente y qué hacer si falla.'],
            [
              t('update.title'),
              'Buscar una versión nueva. Nada se descarga ni se instala sin que lo pidas.',
            ],
          ],
        },
        { go: 'settings' },
      ],
    },
    {
      id: 'how',
      title: 'Cómo funciona',
      blocks: [
        'La aplicación pregunta a GitHub, guarda lo que lee en este equipo y las pantallas enseñan lo guardado. El detalle de una ejecución, un cambio, las ramas o la ficha de un repositorio se pide al abrirlo.',
        { heading: 'Cada cuánto se consulta' },
        'Depende de si la ventana está a la vista o en la bandeja, y de si el repositorio se mueve (ha tenido actividad en los últimos 7 días).',
        {
          words: [
            ['CI en marcha', 'Cada 10 segundos a la vista; cada 2 minutos en la bandeja.'],
            ['CI de un repositorio activo', 'Cada 2 minutos a la vista; cada 5 en la bandeja.'],
            [
              'Alertas, PR y despliegues de un repositorio activo',
              'Cada 5 minutos a la vista; cada 15 en la bandeja.',
            ],
            [
              'Un repositorio parado',
              'La CI, cada 15 minutos (30 en la bandeja). Lo demás, cada hora.',
            ],
            [
              'Cuentas y lista de repositorios',
              'Cada 5 minutos a la vista; cada 15 en la bandeja.',
            ],
          ],
        },
        `«${t('sync.now')}» lo pide todo ya, por tandas. No se atiende si acabas de pulsarlo hace menos de 30 segundos.`,
        'Con la aplicación cerrada no se consulta nada. Si cierras la ventana y hay bandeja del sistema, sigue en la bandeja.',
        { heading: 'Cuando falta algo' },
        `Si una parte no se ha podido leer, la barra de arriba dice qué falta, de quién y desde cuándo es lo que ves. Un fallo pasajero se reintenta solo, como mucho a los 5 minutos. Si hace falta que hagas algo (un token o un permiso), lo dice. Con «${t('state.retry')}» lo pides tú.`,
        'Si GitHub pide que se espere porque son muchas peticiones, se para esa cuenta un rato, de 1 a 15 minutos.',
        `Los datos se dan por antiguos («${t('data.state.stale')}») cuando lo más atrasado tiene más de 75 minutos.`,
        { heading: 'Por qué un aviso puede tardar' },
        {
          list: [
            'Solo se avisa de lo que aparece nuevo, y agrupado.',
            'Con la ventana delante no se avisa.',
            'En la bandeja se consulta más despacio, como en la tabla de arriba.',
            'En el horario de silencio no suena; al acabar llega, como mucho, un resumen.',
            'La aplicación tiene que estar abierta, aunque sea en la bandeja.',
          ],
        },
        {
          go: 'settings',
          settings: 'notices',
          label: `${t('nav.settings')}: ${t('noticeSettings.title')}`,
        },
      ],
    },
    {
      id: 'privacy',
      title: 'Privacidad y seguridad',
      blocks: [
        {
          list: [
            'Solo lectura: a la API de GitHub solo se le piden datos. «Conectar con GitHub», si lo usas, envía además las dos peticiones de inicio de sesión.',
            'El token y la clave del asistente se guardan solo en el llavero del sistema.',
            'Lo leído (incluidos nombres de repositorios privados) queda en una caché de este equipo, solo para tu usuario.',
            'No hay telemetría. Como mucho una vez al día puede mirar si hay una versión nueva, sin token (GitHub ve tu dirección IP); se puede apagar.',
          ],
        },
        { heading: 'Qué se tapa y sus límites' },
        'El código de un secreto, el archivo de un flujo y las diferencias de un cambio pasan, antes de enseñarse, por unas reglas que tapan lo que parece una clave. Las diferencias de los archivos que suelen guardar claves no se enseñan.',
        'El registro de un paso se enseña como lo entrega GitHub. Si lo incluyes en una pregunta al asistente, se tapa antes de enviarlo.',
        'Las reglas no lo reconocen todo: una contraseña corta sin un nombre que la delate podría verse. Si algo se expuso, revócalo, se vea tapado o no.',
        { heading: 'Qué se manda al asistente y cuándo' },
        {
          list: [
            'Solo cuando tú preguntas, y al proveedor que elijas.',
            'Tu pregunta y datos del asunto: títulos, descripciones, nombres de repositorios y de archivos.',
            'Nunca valores de secretos, tokens, contenido de archivos ni correos.',
            'Los repositorios privados, de trabajo o de cliente, solo si los incluyes uno a uno. Los excluidos y los propietarios ocultos, nunca.',
            'El registro de un paso que falló, solo si lo incluyes.',
          ],
        },
      ],
    },
    {
      id: 'keys',
      title: 'Atajos de teclado',
      blocks: [
        {
          keys: [
            [
              ['Ctrl', 'K'],
              'Abrir la paleta: ir a una pantalla o a un repositorio, actualizar, cambiar de propietario o de tema.',
            ],
            [['Ctrl', '1…9'], 'Ir a una pantalla del menú, por su orden.'],
            [['Ctrl', 'F'], `En ${t('nav.today')}, ir al filtro de avisos.`],
            [
              ['↑', '↓'],
              'Con un detalle abierto y el foco en él o en la lista: pasar al anterior o al siguiente.',
            ],
            [['Esc'], 'Cerrar el detalle, un diálogo o una ayuda.'],
            [['Ctrl', 'Intro'], `En ${t('nav.git')}, guardar el commit que estás escribiendo.`],
            [['Ctrl', 'Z'], `En ${t('nav.git')}, deshacer lo último; con Mayús, rehacerlo.`],
            [['?'], `En ${t('nav.git')}, ver todos sus atajos.`],
            [['Tab'], 'Pasar de un control a otro. «' + t('nav.skip') + '» es el primero.'],
          ],
        },
        'En el grafo de ramas: las flechas recorren los cambios, Intro abre uno y «/» lleva al buscador. Dentro del buscador, Intro va al siguiente resultado y Mayús + Intro al anterior.',
        'En Git local: las flechas, Inicio, Fin y las páginas recorren el historial; la tecla de menú o el botón derecho abren las acciones de una fila, y Esc cierra el archivo abierto.',
      ],
    },
    {
      id: 'words',
      title: 'Palabras',
      blocks: [
        {
          words: [
            ['Repositorio', 'La carpeta de un proyecto en GitHub, con su historial.'],
            ['Propietario', 'El usuario o la organización a quien pertenece un repositorio.'],
            [
              'Cambio (commit)',
              'Un guardado en la historia del proyecto, con su autor y su mensaje.',
            ],
            [
              'Rama',
              'Una línea de trabajo aparte. La principal es la buena; las demás salen de ella y vuelven.',
            ],
            ['Pull request (PR)', 'Un cambio propuesto que espera a que alguien lo revise.'],
            ['Fusionar', 'Unir los cambios de una rama con otra; normalmente, con la principal.'],
            ['CI', 'Las comprobaciones automáticas que se ejecutan con cada cambio.'],
            [
              'Flujo y ejecución',
              'Un flujo es una serie de comprobaciones; una ejecución es cada vez que se lanza.',
            ],
            ['Trabajo y paso', 'Las partes de una ejecución: un trabajo tiene varios pasos.'],
            ['Runner', 'El equipo que ejecuta las comprobaciones: de GitHub o tuyo.'],
            [
              'Dependabot',
              'El servicio de GitHub que avisa de fallos en las librerías que usas y propone actualizarlas.',
            ],
            [
              'Alerta y gravedad',
              'Un fallo de seguridad conocido; crítica, alta, media o baja según el daño que puede hacer.',
            ],
            [
              'Secreto filtrado',
              'Una clave o contraseña que quedó escrita en el repositorio. Borrarla no basta: sigue en el historial.',
            ],
            [
              'Despliegue y entorno',
              'Publicar una versión en un sitio donde se usa, por ejemplo producción.',
            ],
            [
              'Etiqueta (versión)',
              'Un nombre puesto a un cambio para marcar una versión, como v1.2.0.',
            ],
            [
              'Token',
              'Una contraseña limitada que creas en GitHub para que la aplicación pueda leer sin usar la tuya.',
            ],
            ['Archivar', 'Dejar un repositorio solo para consultar.'],
            ['Preparar (stage)', 'Elegir qué cambios entrarán en el próximo commit.'],
            ['Traer (fetch)', 'Mirar qué hay nuevo en el remoto sin tocar tus archivos.'],
            [
              'Bajar (pull) y subir (push)',
              'Traer los commits del remoto a tu rama, o enviar los tuyos.',
            ],
            [
              'Guardar aparte (stash)',
              'Apartar cambios sin hacer commit para recuperarlos después.',
            ],
            ['Recolocar (rebase)', 'Poner tus commits encima de otra rama, uno a uno.'],
            ['Conflicto', 'Dos cambios sobre las mismas líneas que git no sabe juntar solo.'],
          ],
        },
      ],
    },
    {
      id: 'trouble',
      title: 'Si algo falla',
      blocks: [
        {
          words: [
            [
              t('data.state.offline'),
              'No se llega a GitHub. Ves lo último leído; se reintenta solo. Comprueba la red.',
            ],
            [
              'Sin permiso',
              'Al token le falta ese permiso. Añádelo en GitHub, de solo lectura, y actualiza.',
            ],
            [
              'Token rechazado o caducado',
              'Crea uno nuevo de solo lectura y vuelve a conectar la cuenta en Ajustes.',
            ],
            [
              t('token.pendingApproval'),
              'Un administrador de la organización tiene que aprobarlo. Mientras, solo se ve lo público.',
            ],
            [
              t('data.state.stale'),
              'La aplicación no estaba abierta o algo no se ha podido leer. Pulsa «' +
                t('sync.now') +
                '».',
            ],
            [
              'Llavero bloqueado',
              'Desbloquea el llavero del sistema y pulsa «' + t('state.retry') + '».',
            ],
            [
              'No se enseña ningún dato',
              'Hay un error en labels.toml. Es a propósito, para no saltarse una exclusión: la aplicación dice la línea.',
            ],
            [
              'No sale el icono en la bandeja',
              'Hace falta la extensión de AppIndicator (Ubuntu la trae). Sin ella, cerrar la ventana cierra la aplicación.',
            ],
            [
              'Un propietario no sale',
              'Puede estar oculto o excluido, o cambió de nombre en GitHub: vuelve a conectarlo.',
            ],
          ],
        },
        { go: 'settings', settings: 'sync', label: `${t('nav.settings')}: ${t('sync.title')}` },
      ],
    },
  ];
}
