![Babylon](source/babylon-banner.png)

<p align="center">
  <a href="README.md">English</a> · <b>Español</b> · <a href="README.pt.md">Português</a>
</p>

> **Babylon** *(v1.0.0 Alpha)* — Un ambicioso editor de texto para worldbuilding y narrativas complejas. Organizá y visualizá tu mundo a través de una Torre de Babel construida desde cero con hojas de papel escritas por vos.

Babylon está pensado para escribir novelas ligeras y proyectos extensos. Mantené tu historia, personajes, worldbuilding, notas y recursos en un solo lugar, escribí en una página ajustable, dibujá los mapas de tu mundo y exportá texto limpio cuando termines.

**Estado:** v1.0.0 Alpha. El desarrollo está activo, así que los formatos, atajos y funciones pueden cambiar.

## Funciones

### Escritura

* **Editor por páginas:** escribí en una página real con tamaño y márgenes ajustables, fuente, tamaño, interlineado, espaciado entre letras, sangría, alineación, letras capitales grandes, y encabezado/pie de página con marcadores para número de página, total de páginas y título. Las estadísticas en vivo muestran páginas, palabras y caracteres.
* **Marcas de formato en el texto:** escribí `**negrita**`, `//cursiva//`, `__subrayado__` y `~~tachado~~` directamente, agregá saltos de página con `===`, y alineá párrafos con `:i:` (izquierda), `:c:` (centro), `:d:` (derecha) o `:j:` (justificado).
* **Imágenes destacadas:** colocá una imagen de tus recursos como imagen destacada o como página completa.
* **Buscar y reemplazar** (`Ctrl + H`), deshacer/rehacer, y atajos para rayas, comillas, saltos de página y separadores de escena.
* **Zoom anclado al cursor o a la selección:** al hacer zoom, la vista se mantiene en el cursor de texto o en la selección, en lugar de saltar al principio de la página. Cada panel conserva su propio zoom.
* **Paneles divididos:** trabajá con uno, dos (lado a lado o apilados), tres o cuatro paneles. Arrastrá pestañas entre paneles.
* **Modo foco:** ocultá distracciones con `F11`.
* **Navegación por páginas:** `Ctrl + ↑/↓` salta entre páginas y mantiene la cámara fija en la hoja en la que estás.
* **Limpieza de líneas vacías:** las líneas vacías entre párrafos se colapsan al abrir un documento, para que el texto quede compacto. Está activado por defecto y se puede desactivar en **Preferencias**. Si pulsás Enter para abrir un párrafo nuevo, se respeta mientras escribís y solo se cierra cuando salís de él y queda vacío.

### Organización del proyecto

* **Árbol del proyecto (mesa de trabajo):** Historia (prólogo, capítulos, epílogo), Personajes, Mundo, Borradores, Esquema, Notas y Recursos, además de una papelera. Cada elemento abierto tiene su propia pestaña.
* **Plantillas de proyecto:** Proyecto en blanco, Novela ligera (primer capítulo, ficha del protagonista y entrada de mundo listos) o Biblia del mundo (fichas de personajes y entradas de mundo).
* **Notas adhesivas:** adjuntá notas a un punto de tu texto.
* **Recursos:** guardá imágenes y archivos de referencia dentro del proyecto.
* **Vista de pizarra:** mirá todo el proyecto como papeles clavados en una pizarra y conectados con hilos. Cambiá la disposición entre Capas, Cuadrícula y Por tipo, usá la rueda para hacer zoom y hacé clic en un papel para ir a él.
* **Vista previa de publicación:** una vista similar a un libro con portada, portadilla, índice, capítulos y contraportada. El título, autor, frase de portada, sinopsis, editorial y año se guardan dentro del proyecto.
* **Proyectos `.novel`:** un solo archivo guarda tus capítulos, personajes, worldbuilding, mapas, pestañas abiertas y configuración de página. Babylon recuerda tus últimos 8 proyectos y pregunta antes de cerrar con cambios sin guardar.
* **Exportar:** `Archivo → Exportar` (`Ctrl + M`) genera texto limpio, sin marcas de formato, etiquetas de alineación ni saltos de página.

### Asistente de escritura con IA

* **Propuestas de reescritura:** seleccioná un pasaje, un capítulo o la novela completa y describí lo que querés. El asistente responde con propuestas que podés comparar lado a lado con el original.
* **Selecciones grandes:** las selecciones largas se dividen por párrafos, así cada parte recibe su propia propuesta. Se filtran las frases repetidas y las propuestas duplicadas.
* **Vos tenés el control:** el documento solo cambia cuando hacés clic en **Aplicar**. **Descartar** rechaza la propuesta.
* **Resúmenes automáticos:** al abrir un proyecto, Babylon resume todos los documentos en orden, del primero al último. Los resúmenes se guardan en una sección oculta dentro del archivo `.novel` que solo lee el asistente, así no se regeneran cada vez que abrís el proyecto.
* **Privado y local:** todo funciona en tu computadora a través de [Ollama](https://ollama.com). El asistente se puede desactivar en **Preferencias**, y el resto de Babylon funciona sin él.
* **Agentes externos (MCP):** Babylon puede exponer un servidor MCP local (desactivado por defecto y protegido con un token) para que herramientas como Cursor, Cline o Claude Code lean el proyecto abierto. Con la escritura habilitada, el agente solo puede *proponer* cambios: aparecen en una ventana flotante de cambios y se aplican únicamente cuando hacés clic en **Aplicar**. Nunca accede a archivos de tu PC.

### Cartografía

* **Mapas estilo viñeta antigua:** costas fractales, contornos a tinta, ondas en el mar, viñeta de pergamino, marco antiguo, rosa de los vientos, líneas de rumbo y una cuadrícula náutica opcional.
* **Pincel de terreno:** agregá o quitá tierra y modelá la costa; ajustá la rugosidad de la costa, los islotes, las ondas del mar y la intensidad de la viñeta.
* **Sellos con contorno a tinta:** montañas, cordilleras, colinas, árboles, bosques, castillos, torres, pueblos, barcos, coronas, estandartes y calaveras, colocados uno por uno o dispersados con un pincel.
* **Rótulos:** estilos para regiones, lugares y mares, con marcos (cartela, cinta y rollo).
* **Rollo del título:** el título del mapa aparece en un elegante rollo de papel encima de la hoja, así nunca tapa el mapa. Podés agregar un subtítulo opcional.
* **Tamaños de hoja:** Vertical, Horizontal, Horizontal grande y Vertical grande. Cambiar el tamaño no estira ni encoge tu mapa.
* **Mesa de trabajo de mapas:** un panel izquierdo lista todos los mapas del proyecto, con renombrar, duplicar y eliminar. **Nuevo mapa** ofrece plantillas (Vacío, Isla, Continente y Archipiélago) con vista previa y un botón de nueva semilla.
* **Dos vistas:** **Normal** para editar y **Vista múltiple**, que muestra cada mapa en una elegante tarjeta de papel con su título.
* **Mapas en Mundo:** los mapas aparecen en el árbol del proyecto, bajo **Mundo**. Al hacer clic en uno se abre una vista previa de solo lectura en la pestaña principal sin salir del editor, y **Editar en Cartografía** te lleva al editor del mapa.

### Personalización

* **Idiomas:** inglés, español y portugués, cambiables en cualquier momento en **Preferencias**.
* **Temas:** Babylon, Oscuro, Medianoche y Claro, o configurá tus propios colores.
* **Fuentes:** copiá archivos `.ttf` u `.otf` en la carpeta `fonts/` junto a Babylon para usarlos en tu manuscrito.
* **Paneles:** mostrá, ocultá o hacé flotar los paneles izquierdo y derecho.
* **Actualizaciones:** Babylon te avisa cuando hay una versión nueva disponible. Podés desactivarlo en Preferencias.

## Capturas de pantalla

<p align="center">
  <img src="docs/screenshots/editor-workspace.png" alt="Editor de escritura con el árbol del proyecto y el panel de formato" width="100%"><br>
  <i>Editor de escritura con el árbol del proyecto a la izquierda y el panel de formato a la derecha.</i>
</p>

<p align="center">
  <img src="docs/screenshots/split-panes.png" alt="Dos paneles del editor lado a lado" width="100%"><br>
  <i>Paneles divididos: dos documentos lado a lado.</i>
</p>

<p align="center">
  <img src="docs/screenshots/themes-dark.png" alt="Tema oscuro" width="100%"><br>
  <i>Tema oscuro.</i>
</p>

<p align="center">
  <img src="docs/screenshots/board-view.png" alt="Vista de pizarra con papeles conectados por hilos" width="100%"><br>
  <i>Vista de pizarra: tu proyecto como papeles conectados por hilos.</i>
</p>

<p align="center">
  <img src="docs/screenshots/publication-preview.png" alt="Vista previa de publicación con la portada de un libro" width="100%"><br>
  <i>Vista previa de publicación con portada, índice y capítulos.</i>
</p>

<p align="center">
  <img src="docs/screenshots/ai-assistant.png" alt="Asistente de escritura con IA mostrando una propuesta comparada con el texto original" width="100%"><br>
  <i>Asistente de escritura con IA: una propuesta comparada con el original, que se aplica solo cuando hacés clic en Aplicar.</i>
</p>

<p align="center">
  <img src="docs/screenshots/cartography-editor.png" alt="Editor de cartografía con un mapa estilo viñeta antigua" width="100%"><br>
  <i>Editor de cartografía: mapa estilo viñeta antigua con el rollo del título encima de la hoja.</i>
</p>

<p align="center">
  <img src="docs/screenshots/map-workbench-multiple-view.png" alt="Mesa de trabajo de mapas en vista múltiple" width="100%"><br>
  <i>Mesa de trabajo de mapas, vista múltiple.</i>
</p>

<p align="center">
  <img src="docs/screenshots/new-map-templates.png" alt="Diálogo de nuevo mapa con plantillas" width="100%"><br>
  <i>Nuevo mapa con plantillas y tamaños de hoja.</i>
</p>

<p align="center">
  <img src="docs/screenshots/world-map-preview.png" alt="Vista previa de solo lectura de un mapa en la pestaña principal" width="100%"><br>
  <i>Vista previa de solo lectura de un mapa desde la categoría Mundo.</i>
</p>

## Requisitos de la IA

El asistente de IA y los resúmenes automáticos funcionan localmente con [Ollama](https://ollama.com). Iniciá Ollama e instalá los modelos:

```bash
ollama pull qwen2.5:7b   # chat y propuestas de escritura
ollama pull qwen3:8b     # resúmenes
```

Sin Ollama, el resto de Babylon funciona con normalidad. La calidad de las propuestas sobre selecciones grandes depende del tamaño del modelo que uses.

## Instalación

Ejecutá el instalador, o descomprimí la versión portable y abrí Babylon. No se necesitan permisos de administrador.

En la pantalla de inicio, abrí un proyecto reciente o creá uno nuevo. Elegí una plantilla (Proyecto en blanco, Novela ligera o Biblia del mundo) y ponele nombre a tu proyecto. Babylon arranca en inglés; cambialo en cualquier momento en **Preferencias**.

## Compilar desde el código fuente

Instalá la cadena de herramientas de **Rust** y ejecutá:

```bash
cargo run --release
```

Para compilar sin el asistente de IA: `cargo build --release --no-default-features` (ver `REMOVE_AI.md`).

Para crear el `.zip` portable y el instalador en Windows (requiere Inno Setup):

```powershell
.\build-release.ps1
```

## Licencia

[MIT](LICENSE.md). Creado por Metal.
