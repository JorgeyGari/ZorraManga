// UI language. English strings in the code are the keys; a MutationObserver swaps text and a few attributes
// to Spanish, so every view (including text set later with textContent) is covered without touching callers.
const ES = {
  // shell
  'Demo data': 'Datos de ejemplo', 'No backend found, showing sample data': 'No hay backend, se muestran datos de ejemplo',
  'Search manga': 'Buscar manga', 'Search manga by title': 'Buscar manga por título', 'Search': 'Buscar', 'Sources': 'Fuentes',
  'Downloads': 'Descargas', 'Settings': 'Ajustes', 'Dark mode': 'Modo oscuro', 'Setup guide': 'Guía de configuración', 'Main': 'Principal',
  // settings sheet
  'Output folder': 'Carpeta de destino', 'No folder chosen': 'Ninguna carpeta elegida', 'Choose folder': 'Elegir carpeta',
  'Kobo device': 'Dispositivo Kobo', 'Language': 'Idioma', 'Interface language': 'Idioma de la interfaz', 'Reading direction': 'Dirección de lectura',
  'Automatic (from the series)': 'Automática (según la serie)', 'Right to left': 'De derecha a izquierda', 'Left to right': 'De izquierda a derecha',
  'Grayscale': 'Escala de grises', 'Split spreads': 'Dividir páginas dobles', 'Crop margins': 'Recortar márgenes',
  'Pack all chapters into one book': 'Juntar todos los capítulos en un solo libro',
  'Chapters in books without a table of contents': 'Capítulos en libros sin índice', 'Ask me each time': 'Preguntarme cada vez',
  'Never look for them': 'No buscarlos nunca', 'Always look for them': 'Buscarlos siempre',
  'This book has no table of contents. Look for its chapters by comparing its pages with other sources?': 'Este libro no tiene índice. ¿Buscar sus capítulos comparando sus páginas con otras fuentes?',
  'This can take a few extra minutes per book, and a chapter may be missed.': 'Puede tardar unos minutos más por libro y es posible que falte algún capítulo.',
  "Don't ask me again (and save my preference)": 'No volver a preguntar (y guardar mi preferencia)',
  'Yes, find chapters': 'Sí, buscar capítulos', 'No, skip': 'No, omitir',
  'Notify about minor updates': 'Avisar de actualizaciones menores', 'Update': 'Actualizar', 'Later': 'Más tarde',
  'Could not update': 'No se pudo actualizar', 'Download the new version from the releases page': 'Descarga la nueva versión desde la página de versiones',
  'Prefer ListadoManga for Spanish details': 'Preferir ListadoManga para detalles en español',
  'Telegram': 'Telegram', 'Eurocomics volumes come from a Telegram channel, read with your own account.': 'Los tomos de Eurocomics vienen de un canal de Telegram, leído con tu propia cuenta.',
  'Channel names': 'Nombres de canales', 'One channel or group name per line.': 'Un nombre de canal o grupo por línea.',
  'Suwayomi URL': 'URL de Suwayomi', 'Bato mirror URL': 'URL del espejo de Bato',
  'Mascot Adventure Girl by pzuh, CC0.': 'Mascota Adventure Girl por pzuh, CC0.', 'Art credits': 'Créditos del arte',
  'Save settings': 'Guardar ajustes', 'Close': 'Cerrar', 'Settings saved': 'Ajustes guardados', 'New downloads use these options.': 'Las nuevas descargas usan estas opciones.',
  'Settings not saved': 'No se guardaron los ajustes', 'Check that the output folder exists and can be written to': 'Comprueba que la carpeta de destino existe y se puede escribir en ella',
  'Could not open the folder dialog': 'No se pudo abrir el selector de carpetas', 'Try again, or restart the app': 'Inténtalo de nuevo o reinicia la aplicación',
  'Could not load settings': 'No se pudieron cargar los ajustes', 'Restart the app; default options are used until then': 'Reinicia la aplicación; hasta entonces se usan las opciones por defecto',
  // home and search
  'Searching manga': 'Buscando manga', 'Loading suggestions': 'Cargando sugerencias', 'Search for a manga to start': 'Busca un manga para empezar',
  'Recently added/updated': 'Añadidos o actualizados recientemente', 'Recently added/updated in the sources': 'Añadidos o actualizados recientemente en las fuentes',
  'Recently updated on AniList': 'Actualizados recientemente en AniList',
  'Popular': 'Populares',
  'Could not load suggestions.': 'No se pudieron cargar las sugerencias.', 'Try again': 'Reintentar', 'No suggestions came back': 'No llegaron sugerencias',
  'Search failed': 'La búsqueda falló', 'Check your connection and try again': 'Comprueba tu conexión e inténtalo de nuevo',
  'Check the spelling or try the original title.': 'Revisa la ortografía o prueba con el título original.', 'Show more results': 'Mostrar más resultados',
  'Looking through the shelves…': 'Mirando las estanterías…', 'Opening the catalogue…': 'Abriendo el catálogo…', 'Finding your manga…': 'Buscando tu manga…',
  'Asking the sources…': 'Consultando las fuentes…', 'Checking Eurocomics…': 'Revisando Eurocomics…', 'Reading the catalogues…': 'Leyendo los catálogos…',
  'Finding your chapters…': 'Buscando tus capítulos…', 'Counting the pages…': 'Contando las páginas…', 'Opening the list…': 'Abriendo la lista…',
  'Gathering details…': 'Reuniendo detalles…', 'Reading the credits…': 'Leyendo los créditos…', 'Checking the editions…': 'Revisando las ediciones…',
  'Filling the shelves…': 'Llenando las estanterías…', 'Picking a few favourites…': 'Eligiendo algunos favoritos…',
  // panel
  'Nothing selected yet': 'Nada seleccionado todavía', 'Pick a book to see its sources and chapters here.': 'Elige un libro para ver aquí sus fuentes y capítulos.',
  'Back to shelf': 'Volver a la estantería', 'Choose chapters': 'Elegir capítulos', 'Show details': 'Ver detalles', 'Sources and chapters': 'Fuentes y capítulos',
  'Details': 'Detalles', 'Volumes': 'Tomos', 'Chapters': 'Capítulos', 'No synopsis available.': 'No hay sinopsis disponible.',
  'No manga selected': 'Ningún manga seleccionado',
  'Search and pick a manga to see where it is available.': 'Busca y elige un manga para ver dónde está disponible.',
  'Gathering manga details': 'Reuniendo detalles del manga', 'Could not load details': 'No se pudieron cargar los detalles', 'The basic info above is still shown': 'La información básica de arriba sigue visible',
  'Title': 'Título', 'Original title': 'Título original', 'Synopsis': 'Sinopsis', 'Authors': 'Autores', 'Artists': 'Dibujantes', 'Publisher': 'Editorial', 'Status': 'Estado',
  'Year': 'Año', 'Start date': 'Fecha de inicio', 'Score': 'Puntuación', 'Genres': 'Géneros', 'Tags': 'Etiquetas', 'Demographic': 'Demografía', 'Age rating': 'Clasificación por edad',
  'Cover': 'Portada', 'Volume details': 'Detalles de los tomos', 'Alternative titles': 'Títulos alternativos', 'Where each detail comes from': 'De dónde sale cada dato',
  'Published in Spanish': 'Publicado en español', 'Releasing': 'En publicación', 'Finished': 'Finalizado', 'Hiatus': 'En pausa', 'Cancelled': 'Cancelado', 'Not yet released': 'Aún sin publicar',
  'Shounen': 'Shōnen', 'Seinen': 'Seinen', 'Shoujo': 'Shōjo', 'Josei': 'Josei',
  'Action': 'Acción', 'Adventure': 'Aventura', 'Comedy': 'Comedia', 'Drama': 'Drama', 'Fantasy': 'Fantasía', 'Horror': 'Terror', 'Mystery': 'Misterio', 'Romance': 'Romance',
  'Sci-Fi': 'Ciencia ficción', 'Slice of Life': 'Recuentos de la vida', 'Sports': 'Deportes', 'Supernatural': 'Sobrenatural', 'Thriller': 'Suspense', 'Psychological': 'Psicológico',
  'Mahou Shoujo': 'Chicas mágicas', 'Mecha': 'Mecha', 'Music': 'Música', 'Ecchi': 'Ecchi',
  // sources and chapters
  'Asking the sources': 'Consultando las fuentes', 'Could not find sources': 'No se encontraron fuentes', 'Check the Suwayomi and Bato mirror URLs in settings': 'Revisa las URL de Suwayomi y del espejo de Bato en los ajustes',
  'No source has this manga. Check the source settings or search another title.': 'Ninguna fuente tiene este manga. Revisa los ajustes de fuentes o busca otro título.',
  'No other source has this manga.': 'Ninguna otra fuente tiene este manga.', 'Chapters unknown': 'Capítulos desconocidos', 'Unknown language': 'Idioma desconocido',
  'Open settings': 'Abrir ajustes', 'Connect Telegram to search Eurocomics': 'Conecta Telegram para buscar en Eurocomics', 'Eurocomics, not connected': 'Eurocomics, sin conectar',
  'Pick a source to list its chapters.': 'Elige una fuente para listar sus capítulos.', 'Finding your chapters': 'Buscando tus capítulos', 'Pick another source or try again': 'Elige otra fuente o inténtalo de nuevo',
  'Select all': 'Seleccionar todo', 'Clear': 'Limpiar', 'Download': 'Descargar', 'Downloaded': 'Descargado',
  'Select': 'Seleccionar', 'Large selection: split into': 'Selección grande: dividir en', '1 book': '1 libro',
  'Chapters: 1-20, 25, 30-40': 'Capítulos: 1-20, 25, 30-40', 'Volumes: 1-20, 25, 30-40': 'Tomos: 1-20, 25, 30-40',
  'Pick chapters by number or interval': 'Elegir capítulos por número o intervalo', 'Pick volumes by number or interval': 'Elegir tomos por número o intervalo',
  'Pack into one book': 'Juntar en un solo libro', 'One file per chapter': 'Un archivo por capítulo',
  // downloads
  'Nothing downloading yet': 'Aún no hay nada descargándose', 'Pick a manga, choose its chapters, then press Download.': 'Elige un manga, marca sus capítulos y pulsa Descargar.',
  'Cancel': 'Cancelar', 'Waiting': 'En espera', 'Saved': 'Guardado', 'Packing CBZ': 'Empaquetando CBZ', 'Opening the archive': 'Abriendo el archivo', 'Failed': 'Falló',
  'Could not cancel': 'No se pudo cancelar', 'Wait for the current file to finish or close the app': 'Espera a que termine el archivo actual o cierra la aplicación',
  'Download did not start': 'La descarga no empezó', 'Check the output folder in settings and try again': 'Revisa la carpeta de destino en los ajustes e inténtalo de nuevo',
  'Download cancelled': 'Descarga cancelada', 'Unknown error': 'Error desconocido',
  'Check your connection and the output folder in settings, then download them again': 'Comprueba tu conexión y la carpeta de destino en los ajustes, y vuelve a descargarlos',
  // telegram
  'Checking Telegram': 'Comprobando Telegram', 'Save keys': 'Guardar claves', 'Send code': 'Enviar código', 'Login code': 'Código de acceso', 'Phone number (with country code)': 'Teléfono (con prefijo del país)',
  'This account uses two-step verification.': 'Esta cuenta usa verificación en dos pasos.', 'Connected to Telegram': 'Conectado a Telegram', 'Could not reach Telegram.': 'No se pudo conectar con Telegram.',
  'API ID': 'API ID', 'API hash': 'API hash',
  // wizard
  'Welcome!': '¡Bienvenido!', 'Hi! I will help you set things up. It takes about a minute.': '¡Hola! Te ayudaré a configurarlo. Lleva un minuto.',
  'ZorraManga finds a manga, lets you pick chapters, and saves them as files for your e-reader or any comic app. I will ask a few quick questions. You can change every answer later in Settings.':
    'ZorraManga busca un manga, te deja elegir capítulos y los guarda como archivos para tu lector electrónico o cualquier app de cómics. Te haré unas preguntas rápidas. Puedes cambiar cada respuesta luego en Ajustes.',
  'Where should downloads go?': '¿Dónde se guardan las descargas?', 'Pick a folder you can find again, like Documents.': 'Elige una carpeta que sepas encontrar, como Documentos.',
  'What do you read on?': '¿En qué lees?', 'Kobo readers get pages sized to fit their screen.': 'En los Kobo las páginas se ajustan al tamaño de su pantalla.',
  'A phone, tablet or computer (no changes)': 'Móvil, tableta u ordenador (sin cambios)', 'Not sure? Keep the first choice. Pages stay as they are.': '¿No estás seguro? Deja la primera opción. Las páginas quedan como están.',
  'Which language do you read in?': '¿En qué idioma lees?', 'I will look for chapters in this language first.': 'Buscaré los capítulos primero en este idioma.',
  'Some manga are missing in some languages. You can switch per series later.': 'Algunos manga no existen en todos los idiomas. Luego puedes cambiarlo por serie.',
  'How do you like to read?': '¿Cómo te gusta leer?', 'This decides which way the pages turn.': 'Esto decide hacia dónde pasan las páginas.',
  'Let the app decide': 'Que decida la app', 'Japanese manga reads right to left, comics left to right. Best choice if unsure.': 'El manga japonés se lee de derecha a izquierda y los cómics de izquierda a derecha. La mejor opción si dudas.',
  'Like Japanese manga: start at the back cover side.': 'Como el manga japonés: se empieza por el lado de la contraportada.', 'Like Western comics and books.': 'Como los cómics y libros occidentales.',
  'One book or many files?': '¿Un libro o varios archivos?', 'When you download several chapters at once, I can save them in a single book.': 'Cuando descargas varios capítulos a la vez, puedo guardarlos en un solo libro.',
  'One file per chapter': 'Un archivo por capítulo', 'Easy to read one by one, and to delete or share a single chapter.': 'Fácil de leer uno a uno y de borrar o compartir un solo capítulo.',
  'One single book': 'Un solo libro', 'All the chapters you pick go into one file, in reading order.': 'Todos los capítulos que elijas van a un archivo, en orden de lectura.',
  // what's new (one line per entry of whatsnew.js; a test checks they are all here)
  'Got it': 'Entendido',
  'Chapter list for Eurocomics volumes: the app finds where each chapter starts by comparing the pages with other sources, and your reader shows them as a table of contents.': 'Lista de capítulos en los tomos de Eurocomics: la app encuentra dónde empieza cada capítulo comparando las páginas con otras fuentes, y tu lector los muestra como índice.',
  'It asks before the first such download. You can change the answer in Settings.': 'Pregunta antes de la primera descarga de este tipo. Puedes cambiar la respuesta en Ajustes.',
  'Better search for Spanish editions of series with a different title, such as Oyasumi Punpun, and for file names with dots instead of spaces.': 'Mejor búsqueda de ediciones en español de series con otro título, como Oyasumi Punpun, y de nombres de archivo con puntos en lugar de espacios.',
  'The default Telegram channel is now Eurocomicss.': 'El canal de Telegram por defecto ahora es Eurocomicss.',
  'Fixed a blank window on some Linux systems with NVIDIA graphics.': 'Arreglada una ventana en blanco en algunos sistemas Linux con gráficos NVIDIA.',
  'A short list of what is new now appears after each update.': 'Después de cada actualización aparece una breve lista de novedades.',
  'Home shelves by genre: pick your favourite genres and get a shelf for each one.': 'Estantes por género en el inicio: elige tus géneros favoritos y tendrás un estante para cada uno.',
  'The whole interface is now available in Spanish.': 'Toda la interfaz está ahora disponible en español.',
  'All set!': '¡Todo listo!', 'Yay! Go find something good to read.': '¡Bien! Ve a buscar algo bueno para leer.',
  'Save to': 'Guardar en', 'Device': 'Dispositivo', 'Reading': 'Lectura', 'Chapters saved as': 'Capítulos guardados como', 'Not chosen': 'Sin elegir',
  'Back': 'Atrás', 'Next': 'Siguiente', "Let's go": 'Vamos', 'Skip for now': 'Omitir por ahora', 'Start reading': 'Empezar a leer', 'Setup done': 'Configuración lista',
  'You can change these any time in Settings.': 'Puedes cambiarlo cuando quieras en Ajustes.',
  'Show 18+ manga in search': 'Mostrar manga +18 en la búsqueda', 'Hide Ecchi-tagged manga': 'Ocultar manga con la etiqueta Ecchi',
  'Show 18+ manga?': '¿Mostrar manga +18?', 'Only if you are an adult.': 'Solo si eres mayor de edad.',
  'Search can hide manga rated 18+. The default is to hide them.': 'La búsqueda puede ocultar el manga clasificado +18. Por defecto se oculta.',
  'No, hide 18+': 'No, ocultar +18', 'Search shows only all-ages manga.': 'La búsqueda muestra solo manga para todos los públicos.',
  'Yes, I am 18 or older': 'Sí, tengo 18 años o más', 'Search also shows adult manga.': 'La búsqueda también muestra manga para adultos.',
  'Do you want your chapters together in one book?': '¿Quieres tus capítulos juntos en un solo libro?',
  '18+ manga': 'Manga +18', 'Shown': 'Se muestra', 'Hidden': 'Oculto',
  'What do you like to read?': '¿Qué te gusta leer?', 'Pick a few. They get their own shelves on the home page.': 'Elige unos cuantos. Tendrán su propia estantería en la página de inicio.',
  'Genres': 'Géneros', 'Default shelves': 'Estanterías por defecto', 'Favourite genres': 'Géneros favoritos', 'Favourite genres (shelves on the home page)': 'Géneros favoritos (estanterías en la página de inicio)',
  // genres
  'Action': 'Acción', 'Adventure': 'Aventura', 'Comedy': 'Comedia', 'Fantasy': 'Fantasía', 'Horror': 'Terror', 'Music': 'Música', 'Mystery': 'Misterio',
  'Psychological': 'Psicológico', 'Sci-Fi': 'Ciencia ficción', 'Slice of Life': 'Recuentos de la vida', 'Sports': 'Deportes', 'Supernatural': 'Sobrenatural', 'Thriller': 'Suspense',
  // telegram dialog
  'under API development tools': 'en Herramientas de desarrollo de API', 'Confirm': 'Confirmar', 'Disconnect': 'Desconectar', 'Two-step password': 'Contraseña de dos pasos',
  'The API ID is a number, like 1234567. Copy it from my.telegram.org.': 'El API ID es un número, como 1234567. Cópialo de my.telegram.org.',
  'You need an API ID and an API hash from Telegram. Create them at': 'Necesitas un API ID y un API hash de Telegram. Créalos en',
  // misc
  'All languages': 'Todos los idiomas',
};

// numbers and names inside the text: [pattern, template]; $1.. are the captures
const PAT = [
  [/^Popular in (.+)$/, (m) => `Populares en ${tr(m[1])}`],
  [/^Choose up to (\d+), or none\.$/, (m) => `Elige hasta ${m[1]}, o ninguno.`],
  [/^Scroll (left|right), (.+)$/, (m) => `Desplazar a la ${m[1] === 'left' ? 'izquierda' : 'derecha'}: ${tr(m[2])}`],
  [/^(\d+) books \(about (\d+ \w+) each\)$/, (m) => `${m[1]} libros (unos ${tr(m[2])} cada uno)`],
  [/^Type numbers like 1-20, 25 \(not "(.*)"\)\.$/, (m) => `Escribe números como 1-20, 25 (no "${m[1]}").`],
  [/^No (chapter|volume) matches that\.$/, (m) => `Ningún ${m[1] === 'chapter' ? 'capítulo' : 'tomo'} coincide.`],
  [/^(\d+) (chapter|page|volume)(s?)$/, (m) => `${m[1]} ${{ chapter: 'capítulo', page: 'página', volume: 'tomo' }[m[2]]}${m[3] ? 's' : ''}`],
  [/^(Chapter|Volume) (.+)$/, (m) => `${m[1] === 'Chapter' ? 'Capítulo' : 'Tomo'} ${m[2]}`],
  [/^(Chapters|Volumes) (.+) to (.+)$/, (m) => `${m[1] === 'Chapters' ? 'Capítulos' : 'Tomos'} ${m[2]} a ${m[3]}`],
  [/^(Chapters|Volumes) in (.+)$/, (m) => `${m[1] === 'Chapters' ? 'Capítulos' : 'Tomos'} en ${m[2]}`],
  [/^(Chapters|Volumes), scroll sideways$/, (m) => `${m[1] === 'Chapters' ? 'Capítulos' : 'Tomos'}, desplázate hacia los lados`],
  [/^Volumes, scroll sideways$/, () => 'Tomos, desplázate hacia los lados'],
  [/^(\d+) of (\d+ \w+) selected$/, (m) => `${m[1]} de ${tr(m[2])} seleccionados`],
  [/^Download (\d+ \w+)$/, (m) => `Descargar ${tr(m[1])}`],
  [/^Download (chapters|volumes)$/, (m) => `Descargar ${m[1] === 'chapters' ? 'capítulos' : 'tomos'}`],
  [/^(\d+) of (\d+ \w+) done(, (\d+) failed)?$/, (m) => `${m[1]} de ${tr(m[2])} listos${m[4] ? `, ${m[4]} fallaron` : ''}`],
  [/^(\d+ \w+) failed$/, (m) => `${tr(m[1])} fallaron`],
  [/^Page (\d+) of (\d+)$/, (m) => `Página ${m[1]} de ${m[2]}`],
  [/^Preparing pages (\d+) of (\d+)$/, (m) => `Preparando páginas ${m[1]} de ${m[2]}`],
  [/^(.+) of (\d+ MB|[\d.]+ GB)$/, (m) => `${m[1]} de ${m[2]}`],
  [/^(.+) of (.+)$/, (m) => (/^(Chapter|Volume|Chapters|Volumes) /.test(m[1]) ? `${tr(m[1])} de ${m[2]}` : null)],
  [/^(Chapters|Volumes) of (.+)$/, (m) => `${m[1] === 'Chapters' ? 'Capítulos' : 'Tomos'} de ${m[2]}`],
  [/^No manga found for "(.*)"$/, (m) => `No se encontró ningún manga para "${m[1]}"`],
  [/^Published in Spanish by (.+)$/, (m) => `Publicado en español por ${m[1]}`],
  [/^Alternative titles \((\d+)\)$/, (m) => `Títulos alternativos (${m[1]})`],
  [/^Other languages \((\d+)\)$/, (m) => `Otros idiomas (${m[1]})`],
  [/^From (.+) and (.+)$/, (m) => `De ${m[1]} y ${m[2]}`],
  [/^From (.+)$/, (m) => `De ${m[1]}`],
  [/^(.+), opens in your browser$/, (m) => `${m[1]}, se abre en el navegador`],
  [/^(.+) language$/, (m) => `Idioma: ${m[1]}`],
  [/^No source has this manga in (.+)\.$/, (m) => `Ninguna fuente tiene este manga en ${m[1]}.`],
  [/^Could not load (chapters|volumes)$/, (m) => `No se pudieron cargar los ${m[1] === 'chapters' ? 'capítulos' : 'tomos'}`],
  [/^This source has no (chapters|volumes) in this language\. Change the language in settings or pick another source\.$/, (m) => `Esta fuente no tiene ${m[1] === 'chapters' ? 'capítulos' : 'tomos'} en este idioma. Cambia el idioma en los ajustes o elige otra fuente.`],
  [/^Connected to (.+)$/, (m) => `Conectado a ${m[1]}`],
  [/^Telegram sent a code( to .+)?\. Look for it in your Telegram app\.$/, (m) => `Telegram envió un código${m[1] ? m[1].replace(' to ', ' a ') : ''}. Búscalo en tu app de Telegram.`],
  [/^(\d+) by (\d+)$/, (m) => `${m[1]} por ${m[2]}`],
  [/^(.+) \((\d+) by (\d+)\)$/, (m) => `${m[1]} (${m[2]} por ${m[3]})`],
  [/^What's new in (\S+)$/, (m) => `Novedades de la versión ${m[1]}`],
  [/^ZorraManga (\S+) is available\. Download and install now\?$/, (m) => `ZorraManga ${m[1]} está disponible. ¿Descargar e instalar ahora?`],
  [/^Version (\S+)$/, (m) => `Versión ${m[1]}`],
  [/^Unknown language$/, () => 'Idioma desconocido'],
  [/^(.+), (\d+ (?:chapter|page|volume)s?)$/, (m) => `${tr(m[1])}, ${tr(m[2])}`],
];

const LANG_KEY = 'uiLang';
export const uiLang = () => localStorage.getItem(LANG_KEY) || ((navigator.language || 'en').toLowerCase().startsWith('es') ? 'es' : 'en');
let lang = uiLang();

function tr(s) {
  if (lang !== 'es') return s;
  const k = s.trim();
  if (!k) return s;
  const lead = s.slice(0, s.indexOf(k)), tail = s.slice(s.indexOf(k) + k.length);
  let out = ES[k];
  if (out == null) {
    for (const [re, f] of PAT) { const m = k.match(re); if (m) { out = f(m); if (out != null) break; } }
  }
  if (out == null) {
    // "<error>. <hint>" composed by the app: translate the hint, keep the error text
    const m = k.match(/^([\s\S]*)\. ([A-Z][^.]*)$/);
    if (m && ES[m[2]]) out = `${m[1]}. ${ES[m[2]]}`;
  }
  return out == null ? s : lead + out + tail;
}
export const t = tr;

const ATTRS = ['title', 'aria-label', 'placeholder', 'aria-valuetext'];
const seen = new WeakMap(); // node or element -> { text: {o, t}, attr: { name: {o, t} } }

function text(n) {
  const e = seen.get(n);
  if (e && n.data === e.t) return;
  const o = n.data, v = tr(o);
  seen.set(n, { o, t: v });
  if (v !== o) n.data = v;
}
function attrs(el) {
  let e = seen.get(el);
  for (const a of ATTRS) {
    const cur = el.getAttribute?.(a);
    if (cur == null) continue;
    e ??= seen.set(el, {}).get(el);
    if (e[a] && cur === e[a].t) continue;
    const v = tr(cur);
    e[a] = { o: cur, t: v };
    if (v !== cur) el.setAttribute(a, v);
  }
}
function walk(root) {
  if (root.nodeType === 3) return text(root);
  if (root.nodeType !== 1) return;
  attrs(root);
  for (const c of root.childNodes) walk(c);
}

/** Re-translate everything already on the page after the language changed. */
function retranslate(root) {
  if (root.nodeType === 3) {
    const e = seen.get(root);
    if (e) { e.t = tr(e.o); root.data = e.t; }
    return;
  }
  if (root.nodeType !== 1) return;
  const e = seen.get(root);
  if (e) for (const a of ATTRS) if (e[a]) { e[a].t = tr(e[a].o); root.setAttribute(a, e[a].t); }
  for (const c of root.childNodes) retranslate(c);
}

export function setUiLang(l) {
  lang = l;
  localStorage.setItem(LANG_KEY, l);
  document.documentElement.lang = l;
  retranslate(document.body);
}

export function startI18n() {
  document.documentElement.lang = lang;
  walk(document.body);
  new MutationObserver((ms) => {
    for (const m of ms) {
      if (m.type === 'characterData') text(m.target);
      else if (m.type === 'attributes') attrs(m.target);
      else m.addedNodes.forEach(walk);
    }
  }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
}
