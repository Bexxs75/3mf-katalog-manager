import type { Language } from '../i18n/types';
import { version } from '../../package.json';

export const currentVersion = version;
export interface ReleaseGroups { new: string[]; improved: string[]; fixed: string[] }
export interface ReleaseNote {
  /** Zero-based entry indices shared by all translations of this release. */
  desktopOnly?: Partial<Record<keyof ReleaseGroups, number[]>>;
  date: string;
  notes: Partial<Record<Language, ReleaseGroups>> & { en: ReleaseGroups };
}
export const releaseNotes: Record<string, ReleaseNote> = {
  "0.21.3": {
    "date": "2026-12-31",
    "desktopOnly": {
      "fixed": [
        0
      ]
    },
    "notes": {
      "en": {
        "new": [
          "FreeCAD (.FCStd) and SolidCraft (.sc) attachments show the preview picture stored in the file; .sc files can now be attached."
        ],
        "improved": [
          "Updated the libraries the app is built with."
        ],
        "fixed": [
          "macOS: “Open in slicer” also works for paths with umlauts or other special characters when OrcaSlicer is set to allow only one instance."
        ]
      },
      "de": {
        "new": [
          "FreeCAD- (.FCStd) und SolidCraft-Anhänge (.sc) zeigen das in der Datei gespeicherte Vorschaubild; .sc-Dateien lassen sich jetzt anhängen."
        ],
        "improved": [
          "Die verwendeten Bibliotheken sind aktualisiert."
        ],
        "fixed": [
          "macOS: „Im Slicer öffnen“ funktioniert auch bei Pfaden mit Umlauten oder anderen Sonderzeichen, wenn OrcaSlicer nur eine Instanz erlaubt."
        ]
      },
      "es": {
        "new": [
          "Los adjuntos de FreeCAD (.FCStd) y SolidCraft (.sc) muestran la imagen de vista previa guardada en el archivo; ahora se pueden adjuntar archivos .sc."
        ],
        "improved": [
          "Se han actualizado las bibliotecas de la aplicación."
        ],
        "fixed": [
          "macOS: «Abrir en el laminador» funciona también con rutas con diéresis u otros caracteres especiales cuando OrcaSlicer solo permite una instancia."
        ]
      },
      "fr": {
        "new": [
          "Les pièces jointes FreeCAD (.FCStd) et SolidCraft (.sc) affichent l’aperçu enregistré dans le fichier ; les fichiers .sc peuvent désormais être joints."
        ],
        "improved": [
          "Les bibliothèques de l’application ont été mises à jour."
        ],
        "fixed": [
          "macOS : « Ouvrir dans le trancheur » fonctionne aussi avec des chemins contenant des accents ou d’autres caractères spéciaux quand OrcaSlicer n’autorise qu’une instance."
        ]
      }
    }
  },
  "0.21.2": {
    "date": "2026-12-30",
    "desktopOnly": {
      "fixed": [
        4,
        5,
        8
      ]
    },
    "notes": {
      "en": {
        "new": [],
        "improved": [],
        "fixed": [
          "Disconnected or full network shares are now named as the cause, and your files and entries stay where they are.",
          "Deleting an entry whose whole catalog or source folder cannot be reached now asks before removing them from the catalog; no file is touched.",
          "Saving, backups and disk checks on slow drives are no longer reported as failed after a time limit.",
          "Empty source folders are pointed out instead of being treated as errors; file names of up to 255 bytes can be deleted and copied.",
          "Model splitter: connector preview and placing now agree, also on hollow parts and rims.",
          "Model splitter: invalid numbers are shown instead of silently changed, and the split button no longer moves while you click it.",
          "Web version: uploading to an upload folder on a network share (SMB) now works.",
          "Web version: attachments removed after a backup can be brought back again after restoring it; they are listed as removed.",
          "The window keeps its maximised or resized state after quitting and after an update.",
          "Models imported from inside a catalog folder now appear in that folder; affected entries are repaired at start. If the file name is taken, the import uses “name (2)”.",
          "The grid view shows all models of a folder again after the grid was narrow and became wide.",
          "Folder names starting with “_” now sort to the top."
        ]
      },
      "de": {
        "new": [],
        "improved": [],
        "fixed": [
          "Getrennte oder volle Netzwerkfreigaben werden jetzt als Ursache genannt, Dateien und Einträge bleiben erhalten.",
          "Ist der ganze Katalog- oder Quellordner eines Eintrags nicht erreichbar, fragt das Löschen jetzt nach, bevor der Eintrag aus dem Katalog entfernt wird; Dateien werden nicht angefasst.",
          "Speichern, Sicherung und Abgleich auf langsamen Laufwerken gelten nicht mehr nach einer Zeitgrenze als gescheitert.",
          "Auf leere Quellordner wird hingewiesen, statt sie als Fehler zu behandeln; Dateinamen bis 255 Byte lassen sich löschen und kopieren.",
          "Modell-Splitter: Vorschau und Setzen der Verbinder stimmen jetzt überein, auch bei Hohlteilen und Rändern.",
          "Modell-Splitter: Ungültige Zahlen werden angezeigt statt still geändert, und der Teilen-Knopf springt beim Klicken nicht mehr weg.",
          "Web-Version: Das Hochladen in einen Upload-Ordner auf einer Netzwerkfreigabe (SMB) funktioniert jetzt.",
          "Web-Version: Nach einer Sicherung entfernte Anhänge lassen sich nach dem Einspielen wiederherstellen; sie stehen dort als entfernt.",
          "Das Fenster behält nach dem Beenden und nach einem Update seine maximierte oder geänderte Größe.",
          "Modelle, die aus einem Katalogordner heraus importiert werden, erscheinen jetzt in diesem Ordner; betroffene Einträge werden beim Start repariert. Ist der Dateiname belegt, verwendet der Import „Name (2)“.",
          "Die Rasteransicht zeigt wieder alle Modelle eines Ordners, nachdem sie schmal war und breit wurde.",
          "Ordnernamen mit „_“ am Anfang stehen jetzt oben."
        ]
      },
      "es": {
        "new": [],
        "improved": [],
        "fixed": [
          "Los recursos de red desconectados o llenos se indican ahora como causa, y los archivos y entradas se conservan.",
          "Si no se puede acceder a toda la carpeta del catálogo o de origen de una entrada, al eliminarla se pide confirmación antes de quitarla del catálogo; no se toca ningún archivo.",
          "Guardar, las copias de seguridad y las comprobaciones en unidades lentas ya no se dan por fallidas tras un límite de tiempo.",
          "Las carpetas de origen vacías se señalan en lugar de tratarse como error; los nombres de hasta 255 bytes se pueden eliminar y copiar.",
          "Divisor de modelos: la vista previa y la colocación de conectores coinciden, también en piezas huecas y bordes.",
          "Divisor de modelos: los números no válidos se muestran en vez de cambiarse sin aviso, y el botón de dividir ya no se mueve al pulsarlo.",
          "Versión web: ya se puede subir a una carpeta de subida en un recurso de red (SMB).",
          "Versión web: los adjuntos quitados después de una copia de seguridad se pueden recuperar tras restaurarla; aparecen como quitados.",
          "La ventana conserva su tamaño maximizado o modificado al salir y tras una actualización.",
          "Los modelos importados desde una carpeta del catálogo aparecen ahora en esa carpeta; las entradas afectadas se reparan al iniciar. Si el nombre ya está ocupado, se usa «nombre (2)».",
          "La vista de cuadrícula vuelve a mostrar todos los modelos de una carpeta después de haber sido estrecha y ensancharse.",
          "Los nombres de carpeta que empiezan por «_» aparecen ahora arriba."
        ]
      },
      "fr": {
        "new": [],
        "improved": [],
        "fixed": [
          "Les partages réseau déconnectés ou pleins sont désormais indiqués comme cause, et les fichiers et entrées sont conservés.",
          "Si le dossier de catalogue ou le dossier source entier d’une entrée est inaccessible, la suppression demande confirmation avant de la retirer du catalogue ; aucun fichier n’est touché.",
          "L’enregistrement, les sauvegardes et les vérifications sur des disques lents ne sont plus signalés comme échoués après un délai.",
          "Les dossiers source vides sont signalés au lieu d’être traités comme des erreurs ; les noms jusqu’à 255 octets peuvent être supprimés et copiés.",
          "Découpeur de modèles : l’aperçu et la pose des connecteurs concordent, y compris sur les pièces creuses et les bords.",
          "Découpeur de modèles : les nombres invalides sont signalés au lieu d’être modifiés, et le bouton de découpe ne bouge plus au clic.",
          "Version web : le téléversement dans un dossier situé sur un partage réseau (SMB) fonctionne.",
          "Version web : les pièces jointes retirées après une sauvegarde peuvent être récupérées après sa restauration ; elles figurent comme retirées.",
          "La fenêtre conserve sa taille agrandie ou modifiée après la fermeture et après une mise à jour.",
          "Les modèles importés depuis un dossier du catalogue apparaissent désormais dans ce dossier ; les entrées concernées sont réparées au démarrage. Si le nom est déjà pris, l’import utilise « nom (2) ».",
          "La vue en grille affiche à nouveau tous les modèles d’un dossier après avoir été étroite puis élargie.",
          "Les noms de dossier commençant par « _ » apparaissent désormais en haut."
        ]
      }
    }
  },
  "0.21.1": {
    "date": "2026-12-29",
    "desktopOnly": {
      "improved": [
        0
      ],
      "fixed": [
        0
      ]
    },
    "notes": {
      "en": {
        "new": [],
        "improved": [
          "The Thingiverse search is no longer labelled experimental."
        ],
        "fixed": [
          "Collection counts and the open collection update right after deleting or restoring models.",
          "Web version: very large 3MF files are now added with their picture, without a 3D preview.",
          "Web version: attachments can be added to models in the upload folder.",
          "On a full network share, incomplete files are no longer reported as saved; the original stays where it is."
        ]
      },
      "de": {
        "new": [],
        "improved": [
          "Die Thingiverse-Suche ist nicht mehr als experimentell gekennzeichnet."
        ],
        "fixed": [
          "Die Zähler der Sammlungen und die geöffnete Sammlung stimmen direkt nach dem Löschen oder Wiederherstellen von Modellen.",
          "Web-Version: Sehr große 3MF-Dateien werden jetzt mit Bild aufgenommen, ohne 3D-Vorschau.",
          "Web-Version: Bei Modellen im Upload-Ordner lassen sich Anhänge hinzufügen.",
          "Auf einer vollen Netzwerkfreigabe werden unvollständige Dateien nicht mehr als gespeichert gemeldet; das Original bleibt erhalten."
        ]
      },
      "es": {
        "new": [],
        "improved": [
          "La búsqueda de Thingiverse ya no está marcada como experimental."
        ],
        "fixed": [
          "Los contadores de las colecciones y la colección abierta se actualizan justo después de eliminar o restaurar modelos.",
          "Versión web: los archivos 3MF muy grandes ahora se añaden con su imagen, sin vista previa 3D.",
          "Versión web: se pueden adjuntar archivos a los modelos de la carpeta de subidas."
        ]
      },
      "fr": {
        "new": [],
        "improved": [
          "La recherche Thingiverse n'est plus indiquée comme expérimentale."
        ],
        "fixed": [
          "Les compteurs des collections et la collection ouverte se mettent à jour juste après la suppression ou la restauration de modèles.",
          "Version web : les très gros fichiers 3MF sont désormais ajoutés avec leur image, sans aperçu 3D.",
          "Version web : on peut joindre des fichiers aux modèles du dossier de téléversement.",
          "Sur un partage réseau plein, les fichiers incomplets ne sont plus signalés comme enregistrés ; l’original est conservé."
        ]
      }
    }
  },
  "0.21.0": {
    "date": "2026-12-25",
    "desktopOnly": { "new": [0, 1, 2, 3, 4, 6], "improved": [0], "fixed": [1, 2, 3, 4, 5] },
    "notes": {
      "en": {
        "new": [
          "Model splitter, built into the app: its own area in the left bar and \"Open in splitter\" in the model context menu. It cuts a model into parts with straight or tilted planes, closes the cut faces and saves the parts as new catalog models next to the original (the original is never changed) or exports them as 3MF or STL. A card \"Where to split?\" measures the model and suggests cutting planes for your printer's bed.",
          "Splitter, choosing the model: a window of its own that you can move and resize, with the catalog folders on the left, the files in the middle and a large preview on the right that you can turn. The search looks through the whole catalog, and the window remembers its size and the last folder.",
          "Splitter, connectors: pegs, loose dowels or a ridge with groove, with a loose, normal or tight fit; where a part grows at a slant, they can be tilted. \"Fit to printer\" can add the connectors automatically and shows the plan before anything is cut.",
          "Splitter, colours: separate a model by colour (the parts keep the project's filaments), hold colour parts in their base part with pegs, an internal rebate or ribs, and paint a model in the 3D view with brush, fill, smart fill or height range; the result is a new painted 3MF for Bambu Studio and OrcaSlicer.",
          "Splitter, AI access (MCP): optional and off by default. An AI program you set up yourself can read the model's measurements and propose steps; nothing runs before you approve it in the splitter, and the AI sees no file paths and no printer names.",
          "Printer Manager: a printer can get its own photo, a nozzle material (a note appears when abrasive filament meets a brass nozzle), a searchable list of checked printer templates when you add one, and the new Bambu AMS 3P template (7 slots).",
          "Picture packs (mechanism): optional, signed packs with manufacturer pictures for the printer templates can be installed under Settings → Services → Add-ons. No pictures are offered yet.",
          "Web version (Docker): it now runs without the desktop app. At start it creates a missing catalog and upgrades an older one, after a checked backup. If something fails, it does not start and your catalog stays as it was. After the upgrade, older versions can no longer open the catalog.",
          "Web version: if restoring a backup was interrupted and another catalog was set afterwards, the server now notices this and stops without changing anything. An interrupted restore is also finished after changing to a newer image.",
          "Several models at once: \"Remove tag\" now also offers \"Remove all tags\". It removes every tag, automatic ones included, from the selected models, after a confirmation that names how many models are affected; it cannot be undone."
        ],
        "improved": [
          "Splitter: plainer wording (\"gap\", \"colour areas\"), and numbers follow the app language."
        ],
        "fixed": [
          "Backup: a catalog whose folder is the root of a network share or drive can be restored again, and an unknown network folder is named as the reason.",
          "Slicer reports: \"Also add to the catalog\" works again.",
          "Colour layers: loose small colour pieces that stand only on a point or an edge are marked for printing with supports, so OrcaSlicer no longer rejects the file with \"empty first layer\"; parts no longer lie over the plate border or on top of each other.",
          "\"Reset catalog\" always saves a backup of the catalog first and empties nothing if that backup fails.",
          "Settings window: Ctrl+W (Cmd+W on macOS) closes it, like Esc.",
          "Model chooser and settings window: on Windows and macOS they now stay in front of the main window. The settings window closes when it opens something in the main window, and the splitter's model selection area no longer stays highlighted.",
          "Source link of a model: a click on the shortened link opens the full saved address in the default browser."
        ]
      },
      "de": {
        "new": [
          "Modell-Splitter, in die App eingebaut: eigener Bereich in der linken Leiste und „Im Splitter öffnen“ im Kontextmenü eines Modells. Er teilt ein Modell mit geraden oder schrägen Ebenen in Teile, schließt die Schnittflächen und speichert die Teile als neue Katalogmodelle neben dem Original (das Original wird nie verändert) oder exportiert sie als 3MF oder STL. Eine Karte „Wo teilen?“ vermisst das Modell und schlägt Schnittebenen für das Druckbett deines Druckers vor.",
          "Splitter, Modellwahl: ein eigenes Fenster, das du verschieben und in der Größe ändern kannst, links die Ordner des Katalogs, in der Mitte die Dateien und rechts eine große, drehbare Vorschau. Die Suche geht durch den ganzen Katalog, und das Fenster merkt sich Größe und letzten Ordner.",
          "Splitter, Verbindungen: Zapfen, lose Dübel oder eine Leiste mit Nut, mit lockerem, normalem oder festem Sitz; wo ein Teil schräg wächst, lassen sie sich neigen. „An Drucker anpassen“ kann die Verbindungen automatisch setzen und zeigt den Plan, bevor etwas geschnitten wird.",
          "Splitter, Farben: ein Modell nach Farben trennen (die Teile behalten die Filamente des Projekts), Farbteile mit Zapfen, innerem Falz oder Rippen im Grundteil halten und ein Modell in der 3D-Ansicht mit Pinsel, Füllung, Smart-Füllung oder Höhenbereich bemalen; das Ergebnis ist eine neue bemalte 3MF für Bambu Studio und OrcaSlicer.",
          "Splitter, KI-Zugang (MCP): optional und standardmäßig aus. Ein KI-Programm, das du selbst einrichtest, kann die Maße des Modells lesen und Schritte vorschlagen; nichts läuft, bevor du es im Splitter bestätigst, und die KI sieht weder Dateipfade noch Druckernamen.",
          "Druckerverwaltung: Ein Drucker kann ein eigenes Foto bekommen, ein Düsenmaterial (ein Hinweis erscheint, wenn abrasives Filament auf eine Messingdüse trifft), beim Hinzufügen eine durchsuchbare Liste geprüfter Druckervorlagen und die neue Vorlage Bambu AMS 3P (7 Plätze).",
          "Bilder-Pakete (Mechanismus): Optionale, signierte Pakete mit Herstellerbildern für die Druckervorlagen lassen sich unter Einstellungen → Dienste → Add-ons installieren. Bisher werden keine Bilder angeboten.",
          "Web-Version (Docker): Sie läuft jetzt ohne Desktop-App. Beim Start legt sie einen fehlenden Katalog an und aktualisiert einen älteren, vorher mit geprüfter Sicherung. Klappt etwas nicht, startet sie nicht und dein Katalog bleibt, wie er war. Nach der Aktualisierung können ältere Versionen den Katalog nicht mehr öffnen.",
          "Web-Version: Wurde das Einspielen einer Sicherung unterbrochen und danach ein anderer Katalog eingestellt, erkennt der Server das jetzt und bricht ohne Änderung ab. Ein unterbrochenes Einspielen wird auch nach dem Wechsel auf ein neueres Image abgeschlossen.",
          "Mehrere Modelle auf einmal: „Tag entfernen“ bietet jetzt auch „Alle Tags entfernen“. Das entfernt jeden Tag, auch automatische, von den ausgewählten Modellen, nach einer Rückfrage mit der Zahl der betroffenen Modelle; es lässt sich nicht rückgängig machen."
        ],
        "improved": [
          "Splitter: einfachere Begriffe („Spiel“, „Farbbereiche“), und Zahlen folgen der Sprache der App."
        ],
        "fixed": [
          "Sicherung: Ein Katalog, dessen Ordner die Wurzel einer Netzwerkfreigabe oder eines Laufwerks ist, lässt sich wieder einspielen, und ein unbekannter Netzwerkordner wird als Grund genannt.",
          "Slicer-Meldungen: „Auch in den Katalog aufnehmen“ funktioniert wieder.",
          "Farbschichten: Lose kleine Farbstücke, die nur auf einem Punkt oder einer Kante stehen, werden für den Druck mit Stützen markiert, sodass OrcaSlicer die Datei nicht mehr mit „leere erste Schicht“ ablehnt; Teile liegen nicht mehr über dem Plattenrand oder aufeinander.",
          "„Katalog zurücksetzen“ sichert den Katalog immer zuerst und leert nichts, wenn die Sicherung fehlschlägt.",
          "Einstellungsfenster: Strg+W (Cmd+W auf macOS) schließt es, wie Esc.",
          "Modellwahl und Einstellungsfenster: Unter Windows und macOS bleiben sie jetzt vor dem Hauptfenster. Das Einstellungsfenster schließt sich, wenn du daraus etwas im Hauptfenster öffnest, und die Fläche zur Modellwahl im Splitter bleibt nicht mehr hervorgehoben.",
          "Quell-Link eines Modells: Ein Klick auf den gekürzten Link öffnet die vollständige gespeicherte Adresse im Standardbrowser."
        ]
      },
      "es": {
        "new": [
          "Divisor de modelos, integrado en la aplicación: área propia en la barra izquierda y «Abrir en el divisor» en el menú contextual de un modelo. Divide un modelo en piezas con planos rectos o inclinados, cierra las caras de corte y guarda las piezas como modelos nuevos del catálogo junto al original (el original nunca se modifica) o las exporta como 3MF o STL. Una tarjeta «¿Dónde dividir?» mide el modelo y sugiere planos de corte para la cama de tu impresora.",
          "Divisor, elección del modelo: una ventana propia que puedes mover y redimensionar, con las carpetas del catálogo a la izquierda, los archivos en el centro y a la derecha una vista previa grande que se puede girar. La búsqueda recorre todo el catálogo y la ventana recuerda su tamaño y la última carpeta.",
          "Divisor, conexiones: pivotes, espigas sueltas o una cresta con ranura, con ajuste holgado, normal o apretado; donde una pieza crece en diagonal, se pueden inclinar. «Ajustar a la impresora» puede colocar las conexiones automáticamente y muestra el plan antes de cortar nada.",
          "Divisor, colores: separar un modelo por colores (las piezas conservan los filamentos del proyecto), sujetar las piezas de color en la pieza base con pivotes, un rebaje interior o nervios, y pintar un modelo en la vista 3D con pincel, relleno, relleno inteligente o rango de altura; el resultado es un nuevo 3MF pintado para Bambu Studio y OrcaSlicer.",
          "Divisor, acceso de IA (MCP): opcional y desactivado de forma predeterminada. Un programa de IA que configuras tú mismo puede leer las medidas del modelo y proponer pasos; nada se ejecuta antes de que lo apruebes en el divisor, y la IA no ve rutas de archivos ni nombres de impresoras.",
          "Gestor de impresoras: una impresora puede tener su propia foto, un material de boquilla (aparece un aviso cuando un filamento abrasivo se encuentra con una boquilla de latón), una lista con búsqueda de plantillas de impresoras verificadas al añadir una y la nueva plantilla Bambu AMS 3P (7 ranuras).",
          "Paquetes de imágenes (mecanismo): en Ajustes → Servicios → Add-ons se pueden instalar paquetes opcionales y firmados con imágenes de fabricantes para las plantillas de impresoras. Por ahora no se ofrece ninguna imagen.",
          "Versión web (Docker): ahora funciona sin la aplicación de escritorio. Al iniciarse crea el catálogo si falta y actualiza uno más antiguo, tras una copia de seguridad comprobada. Si algo falla, no se inicia y tu catálogo queda como estaba. Después de la actualización, las versiones anteriores ya no pueden abrir el catálogo.",
          "Versión web: si se interrumpió la restauración de una copia de seguridad y después se configuró otro catálogo, el servidor ahora lo detecta y se detiene sin cambiar nada. Una restauración interrumpida también se termina después de cambiar a una imagen más nueva.",
          "Varios modelos a la vez: «Quitar etiqueta» ofrece ahora también «Quitar todas las etiquetas». Quita todas las etiquetas, también las automáticas, de los modelos seleccionados, tras una confirmación que indica cuántos modelos se ven afectados; no se puede deshacer."
        ],
        "improved": [
          "Divisor: términos más sencillos («holgura», «zonas de color») y los números siguen el idioma de la aplicación."
        ],
        "fixed": [
          "Copia de seguridad: un catálogo cuya carpeta es la raíz de un recurso de red o de una unidad vuelve a poder restaurarse, y se indica como motivo una carpeta de red desconocida.",
          "Avisos del laminador: «Añadir también al catálogo» vuelve a funcionar.",
          "Capas de color: las piezas de color pequeñas y sueltas que solo se apoyan en un punto o un borde se marcan para imprimirse con soportes, de modo que OrcaSlicer ya no rechaza el archivo con «primera capa vacía»; las piezas ya no quedan sobre el borde de la placa ni unas sobre otras.",
          "«Restablecer catálogo» guarda siempre primero una copia de seguridad del catálogo y no vacía nada si esa copia falla.",
          "Ventana de ajustes: Ctrl+W (Cmd+W en macOS) la cierra, igual que Esc.",
          "Elección del modelo y ventana de ajustes: en Windows y macOS ahora permanecen delante de la ventana principal. La ventana de ajustes se cierra cuando abre algo en la ventana principal, y la zona de elección del modelo del divisor ya no se queda resaltada.",
          "Enlace de origen de un modelo: un clic en el enlace abreviado abre la dirección completa guardada en el navegador predeterminado.",
          "En un recurso de red lleno, los archivos incompletos ya no se dan por guardados; el original se conserva."
        ]
      },
      "fr": {
        "new": [
          "Découpeur de modèles, intégré à l’application : zone dédiée dans la barre de gauche et « Ouvrir dans le découpeur » dans le menu contextuel d’un modèle. Il découpe un modèle en pièces avec des plans droits ou inclinés, referme les faces de coupe et enregistre les pièces comme nouveaux modèles du catalogue à côté de l’original (l’original n’est jamais modifié) ou les exporte en 3MF ou STL. Une carte « Où découper ? » mesure le modèle et propose des plans de coupe pour le plateau de ton imprimante.",
          "Découpeur, choix du modèle : une fenêtre à part que tu peux déplacer et redimensionner, avec les dossiers du catalogue à gauche, les fichiers au milieu et à droite un grand aperçu que tu peux faire pivoter. La recherche parcourt tout le catalogue, et la fenêtre retient sa taille et le dernier dossier.",
          "Découpeur, connexions : tenons, chevilles libres ou nervure avec rainure, avec un jeu lâche, normal ou serré ; là où une pièce pousse en biais, elles peuvent être inclinées. « Adapter à l’imprimante » peut placer les connexions automatiquement et montre le plan avant toute coupe.",
          "Découpeur, couleurs : séparer un modèle par couleurs (les pièces gardent les filaments du projet), maintenir les pièces de couleur dans leur pièce de base avec des tenons, une feuillure intérieure ou des nervures, et peindre un modèle dans la vue 3D avec pinceau, remplissage, remplissage intelligent ou plage de hauteur ; le résultat est un nouveau 3MF peint pour Bambu Studio et OrcaSlicer.",
          "Découpeur, accès IA (MCP) : facultatif et désactivé par défaut. Un programme d’IA que tu configures toi-même peut lire les dimensions du modèle et proposer des étapes ; rien ne s’exécute avant que tu l’approuves dans le découpeur, et l’IA ne voit ni chemins de fichiers ni noms d’imprimantes.",
          "Gestionnaire d’imprimantes : une imprimante peut recevoir sa propre photo, un matériau de buse (une note apparaît quand un filament abrasif rencontre une buse en laiton), une liste avec recherche de modèles d’imprimantes vérifiés à l’ajout et le nouveau modèle Bambu AMS 3P (7 emplacements).",
          "Paquets d’images (mécanisme) : des paquets facultatifs et signés avec des images de fabricants pour les modèles d’imprimantes s’installent dans Réglages → Services → Add-ons. Aucune image n’est proposée pour l’instant.",
          "Version web (Docker) : elle fonctionne maintenant sans l’application de bureau. Au démarrage, elle crée un catalogue manquant et met à niveau un catalogue plus ancien, après une sauvegarde vérifiée. Si une étape échoue, elle ne démarre pas et ton catalogue reste tel quel. Après la mise à niveau, les versions plus anciennes ne peuvent plus ouvrir le catalogue.",
          "Version web : si la restauration d’une sauvegarde a été interrompue et qu’un autre catalogue a ensuite été configuré, le serveur le détecte maintenant et s’arrête sans rien modifier. Une restauration interrompue est aussi terminée après le passage à une image plus récente.",
          "Plusieurs modèles à la fois : « Retirer un tag » propose maintenant aussi « Retirer tous les tags ». Cela retire tous les tags, automatiques compris, des modèles sélectionnés, après une confirmation qui indique le nombre de modèles concernés ; c’est irréversible."
        ],
        "improved": [
          "Découpeur : termes plus simples (« jeu », « zones de couleur ») et les nombres suivent la langue de l’application."
        ],
        "fixed": [
          "Sauvegarde : un catalogue dont le dossier est la racine d’un partage réseau ou d’un lecteur peut de nouveau être restauré, et un dossier réseau inconnu est indiqué comme motif.",
          "Signalements du trancheur : « Ajouter aussi au catalogue » fonctionne de nouveau.",
          "Couches de couleur : les petites pièces de couleur libres qui ne reposent que sur un point ou une arête sont marquées pour être imprimées avec des supports, si bien qu’OrcaSlicer ne rejette plus le fichier avec « première couche vide » ; les pièces ne dépassent plus le bord du plateau et ne se chevauchent plus.",
          "« Réinitialiser le catalogue » enregistre toujours d’abord une sauvegarde du catalogue et ne vide rien si cette sauvegarde échoue.",
          "Fenêtre des réglages : Ctrl+W (Cmd+W sous macOS) la ferme, comme Échap.",
          "Choix du modèle et fenêtre des réglages : sous Windows et macOS, elles restent désormais devant la fenêtre principale. La fenêtre des réglages se ferme quand elle ouvre quelque chose dans la fenêtre principale, et la zone de choix du modèle du découpeur ne reste plus surlignée.",
          "Lien source d’un modèle : un clic sur le lien raccourci ouvre l’adresse complète enregistrée dans le navigateur par défaut."
        ]
      }
    }
  },
  "0.20.1": {
    "date": "2026-12-13",
    "notes": {
      "en": {
        "new": [
          "Safety copy of the catalog when you install a new version by hand: the first start of a newer version copies the catalog database to the update-backups folder before it is migrated, as the update from the app does."
        ],
        "improved": [
          "Web: printer previews of open print jobs are only requested by sessions that may change the catalog; read-only sessions show the placeholder."
        ],
        "fixed": [
          "Renaming and moving files and folders is safer when another program changes the same folder at the same time: an entry that appears under the new name in that moment is never replaced or removed, and if the old file cannot be removed after copying, both files stay and the message says so.",
          "Windows: renaming and moving also work for very long paths."
        ]
      },
      "de": {
        "new": [
          "Sicherung des Katalogs beim Installieren einer neuen Version von Hand: Der erste Start einer neueren Version kopiert die Katalog-Datenbank vor der Migration in den Ordner update-backups, wie das Update aus der App."
        ],
        "improved": [
          "Web: Druckervorschaubilder offener Druckaufträge werden nur noch von Sitzungen angefordert, die den Katalog ändern dürfen; lesende Sitzungen zeigen den Platzhalter."
        ],
        "fixed": [
          "Das Umbenennen und Verschieben von Dateien und Ordnern ist sicherer, wenn ein anderes Programm gleichzeitig denselben Ordner verändert: Ein Eintrag, der in diesem Moment unter dem neuen Namen entsteht, wird nie ersetzt oder entfernt, und lässt sich die alte Datei nach dem Kopieren nicht entfernen, bleiben beide Dateien erhalten und die Meldung sagt das.",
          "Windows: Umbenennen und Verschieben funktionieren auch bei sehr langen Pfaden."
        ]
      },
      "es": {
        "new": [
          "Copia de seguridad del catálogo al instalar una versión nueva a mano: el primer inicio de una versión más reciente copia la base de datos del catálogo a la carpeta update-backups antes de migrarla, como la actualización desde la aplicación."
        ],
        "improved": [
          "Web: las vistas previas de la impresora de los trabajos de impresión abiertos solo las piden las sesiones que pueden cambiar el catálogo; las sesiones de solo lectura muestran el marcador."
        ],
        "fixed": [
          "Cambiar el nombre y mover archivos y carpetas es más seguro cuando otro programa modifica la misma carpeta a la vez: una entrada que aparece con el nombre nuevo en ese instante nunca se reemplaza ni se elimina, y si el archivo antiguo no se puede eliminar tras copiarlo, se conservan ambos archivos y el mensaje lo indica.",
          "Windows: cambiar el nombre y mover también funcionan con rutas muy largas."
        ]
      },
      "fr": {
        "new": [
          "Copie de sécurité du catalogue lors de l'installation manuelle d'une nouvelle version : le premier démarrage d'une version plus récente copie la base de données du catalogue dans le dossier update-backups avant la migration, comme la mise à jour depuis l'application."
        ],
        "improved": [
          "Web : les aperçus d'imprimante des travaux d'impression ouverts ne sont demandés que par les sessions autorisées à modifier le catalogue ; les sessions en lecture seule affichent l'espace réservé."
        ],
        "fixed": [
          "Renommer et déplacer des fichiers et des dossiers est plus sûr lorsqu'un autre programme modifie le même dossier en même temps : une entrée qui apparaît sous le nouveau nom à ce moment n'est jamais remplacée ni supprimée, et si l'ancien fichier ne peut pas être supprimé après la copie, les deux fichiers sont conservés et le message l'indique.",
          "Windows : renommer et déplacer fonctionnent aussi avec des chemins très longs."
        ]
      }
    }
  },
  "0.20.0": {
    "date": "2026-12-08",
    "notes": {
      "en": {
        "new": [
          "Settings: an overview on the left with search and a mark for changed settings, and on the desktop a window of its own that stays open next to the catalog.",
          "Remove from catalog can be undone: the entries go to the trash for 7 days (the files on disk stay untouched), and the trash marks them.",
          "Fusion (.f3d) files can be kept as companion files, also in the web version.",
          "The detail view lists the collections a model is in; in the list view every folder section has a box in the header row that selects all its models.",
          "Several bundles can be moved at once from the bundle card's right-click menu, which also adds to a collection and sets a license.",
          "The creator can be set and changed by hand (detail page, selection bar, right-click menu, bundles) and filtered.",
          "3D view: the model color is selectable (file colors, uniform gray or a custom color).",
          "A new switch \"Include subfolders\" decides whether a folder shows the models of its subfolders."
        ],
        "improved": [
          "Web: large models are no longer rejected on import (higher default limits), and a bulk action on a large selection waits and retries instead of reporting models as failed.",
          "Several clearer messages and four-language texts for the trash and the web server."
        ],
        "fixed": [
          "Rename no longer overwrites a file or folder that appears at the target name meanwhile.",
          "Settings window: the change counter starts at 0 on every opening, the title follows the language, and sizes and positions behave correctly on narrow windows and on Windows and macOS.",
          "Printer sync (Moonraker): a print that ran longer than 48 hours before connecting is taken over after it ends.",
          "Right-click menu: the \"Move to trash?\" question no longer cuts off its buttons in English, Spanish and French.",
          "Disk sync: the highlight of new files appears at once and the button keeps its width while running.",
          "Settings: the main window and the settings window share one update check, and switching the update channel no longer leaves a download of the old channel ready to install; changes made in both windows at once are applied in order.",
          "The settings window opens centered over the main window on every system, and a remembered size that does not fit the screen is replaced by the standard size.",
          "Creator filter: long names are shortened with a tooltip; side panel in Comfort density: action buttons sit in rows and leave more height to the content.",
          "Web: removing a whole folder from the catalog can now be undone too, and importing a single model from a removed folder again restores its folders.",
          "The detail page asks before a click on a collection drops unsaved changes."
        ]
      },
      "de": {
        "new": [
          "Einstellungen: Übersicht links mit Suche und Markierung geänderter Einstellungen, am Desktop in einem eigenen Fenster, das neben dem Katalog offen bleibt.",
          "„Aus dem Katalog entfernen“ lässt sich rückgängig machen: Die Einträge liegen 7 Tage im Papierkorb (die Dateien auf der Festplatte bleiben unberührt), der Papierkorb kennzeichnet sie.",
          "Fusion-Dateien (.f3d) lassen sich als Begleitdateien aufbewahren, auch in der Web-Version.",
          "Die Detailansicht listet die Sammlungen eines Modells; in der Listenansicht hat jeder Ordnerabschnitt ein Kästchen in der Kopfzeile, das alle seine Modelle auswählt.",
          "Das Rechtsklickmenü einer Bündelkarte verschiebt mehrere Bündel auf einmal, fügt zu einer Sammlung hinzu und setzt eine Lizenz.",
          "Der Ersteller lässt sich von Hand setzen und ändern (Detailseite, Auswahlleiste, Rechtsklickmenü, Bündel) und filtern.",
          "3D-Ansicht: Die Modellfarbe ist wählbar (Dateifarben, einheitliches Grau oder eigene Farbe).",
          "Ein neuer Schalter „Unterordner einbeziehen“ bestimmt, ob ein Ordner die Modelle seiner Unterordner zeigt."
        ],
        "improved": [
          "Web: Große Modelle werden beim Import nicht mehr abgelehnt (höhere Standardgrenzen), und eine Sammelaktion auf einer großen Auswahl wartet und versucht es erneut, statt Modelle als fehlgeschlagen zu melden.",
          "Mehrere verständlichere Meldungen und viersprachige Texte für Papierkorb und Web-Server."
        ],
        "fixed": [
          "Umbenennen überschreibt keine Datei und keinen Ordner mehr, der in der Zwischenzeit unter dem Zielnamen auftaucht.",
          "Einstellungsfenster: Der Änderungszähler beginnt bei jedem Öffnen bei 0, der Titel folgt der Sprache, Größe und Lage stimmen in schmalen Fenstern sowie unter Windows und macOS.",
          "Druckersynchronisation (Moonraker): Ein Druck, der vor der Verbindung länger als 48 Stunden lief, wird nach seinem Ende übernommen.",
          "Rechtsklickmenü: Die Rückfrage „In den Papierkorb verschieben?“ schneidet ihre Schaltflächen auf Englisch, Spanisch und Französisch nicht mehr ab.",
          "Abgleich mit der Festplatte: Die Hervorhebung neuer Dateien erscheint sofort, und die Schaltfläche behält beim Lauf ihre Breite.",
          "Einstellungen: Hauptfenster und Einstellungsfenster teilen sich eine Aktualisierungsprüfung, und ein Kanalwechsel lässt keinen Download des alten Kanals mehr zur Installation stehen; Änderungen in beiden Fenstern gleichzeitig werden geordnet übernommen.",
          "Das Einstellungsfenster öffnet auf jedem System über dem Hauptfenster zentriert, und eine gemerkte Größe, die nicht auf den Bildschirm passt, wird durch die Standardgröße ersetzt.",
          "Ersteller-Filter: Lange Namen werden mit Tooltip gekürzt; Seitenpanel in der Dichte „Komfort“: Die Aktionsknöpfe stehen in Reihen und lassen dem Inhalt mehr Höhe.",
          "Web: Auch das Entfernen eines ganzen Ordners aus dem Katalog lässt sich jetzt rückgängig machen, und der einzelne erneute Import eines Modells aus einem entfernten Ordner stellt dessen Ordner wieder her.",
          "Die Detailseite fragt nach, bevor ein Klick auf eine Sammlung ungespeicherte Änderungen verwirft."
        ]
      },
      "es": {
        "new": [
          "Ajustes: resumen a la izquierda con búsqueda y marca de los ajustes cambiados; en el escritorio, en una ventana propia que permanece abierta junto al catálogo.",
          "«Quitar del catálogo» se puede deshacer: las entradas pasan 7 días en la papelera (los archivos del disco no se tocan) y la papelera las señala.",
          "Los archivos de Fusion (.f3d) se pueden guardar como archivos asociados, también en la versión web.",
          "La vista de detalle lista las colecciones de un modelo; en la vista de lista, cada sección de carpeta tiene una casilla en la cabecera que selecciona todos sus modelos.",
          "El menú contextual de una tarjeta de paquete mueve varios paquetes a la vez, añade a una colección y asigna una licencia.",
          "El creador se puede fijar y cambiar a mano (página de detalle, barra de selección, menú contextual, paquetes) y filtrar.",
          "Vista 3D: el color del modelo es seleccionable (colores del archivo, gris uniforme o color propio).",
          "Un nuevo interruptor «Incluir subcarpetas» decide si una carpeta muestra los modelos de sus subcarpetas."
        ],
        "improved": [
          "Web: los modelos grandes ya no se rechazan al importar (límites predeterminados más altos), y una acción masiva sobre una selección grande espera y reintenta en lugar de notificar fallos.",
          "Varios mensajes más claros y textos en cuatro idiomas para la papelera y el servidor web."
        ],
        "fixed": [
          "Renombrar ya no sobrescribe un archivo o carpeta que aparece con el nombre de destino durante la operación.",
          "Ventana de ajustes: el contador de cambios empieza en 0 en cada apertura, el título sigue el idioma, y tamaño y posición se comportan bien en ventanas estrechas y en Windows y macOS.",
          "Sincronización de impresora (Moonraker): una impresión que duró más de 48 horas antes de conectar se incorpora al terminar.",
          "Menú contextual: la pregunta «¿Mover a la papelera?» ya no corta sus botones en inglés, español y francés.",
          "Comparación con el disco: el resaltado de archivos nuevos aparece al instante y el botón mantiene su anchura durante la ejecución.",
          "Ajustes: la ventana principal y la de ajustes comparten una comprobación de actualizaciones, y cambiar de canal ya no deja lista para instalar una descarga del canal anterior; los cambios hechos a la vez en ambas ventanas se aplican en orden.",
          "La ventana de ajustes se abre centrada sobre la ventana principal en cualquier sistema, y un tamaño recordado que no cabe en la pantalla se sustituye por el tamaño estándar.",
          "Filtro de creador: los nombres largos se acortan con una descripción emergente; panel lateral en densidad Cómoda: los botones de acción van en filas y dejan más altura al contenido.",
          "Web: quitar del catálogo una carpeta entera también se puede deshacer, y al importar de nuevo un modelo suelto de una carpeta quitada se restauran sus carpetas.",
          "La página de detalle pregunta antes de que un clic en una colección descarte cambios sin guardar."
        ]
      },
      "fr": {
        "new": [
          "Réglages : aperçu à gauche avec recherche et marque des réglages modifiés ; sur le poste de travail, dans une fenêtre propre qui reste ouverte à côté du catalogue.",
          "« Retirer du catalogue » peut être annulé : les entrées passent 7 jours dans la corbeille (les fichiers sur le disque ne sont pas touchés) et la corbeille les signale.",
          "Les fichiers Fusion (.f3d) peuvent être conservés comme fichiers associés, aussi dans la version web.",
          "La vue détaillée liste les collections d’un modèle ; dans la vue liste, chaque section de dossier a une case dans l’en-tête qui sélectionne tous ses modèles.",
          "Le menu contextuel d’une carte de lot déplace plusieurs lots à la fois, ajoute à une collection et définit une licence.",
          "Le créateur peut être défini et modifié à la main (page de détail, barre de sélection, menu contextuel, lots) et filtré.",
          "Vue 3D : la couleur du modèle est au choix (couleurs du fichier, gris uniforme ou couleur personnalisée).",
          "Un nouvel interrupteur « Inclure les sous-dossiers » décide si un dossier affiche les modèles de ses sous-dossiers."
        ],
        "improved": [
          "Web : les gros modèles ne sont plus refusés à l’import (limites par défaut plus élevées), et une action groupée sur une grande sélection attend et réessaie au lieu de signaler des échecs.",
          "Plusieurs messages plus clairs et des textes en quatre langues pour la corbeille et le serveur web."
        ],
        "fixed": [
          "Renommer n’écrase plus un fichier ou un dossier qui apparaît sous le nom cible entre-temps.",
          "Fenêtre des réglages : le compteur de modifications repart de 0 à chaque ouverture, le titre suit la langue, et la taille et la position se comportent correctement sur les fenêtres étroites et sous Windows et macOS.",
          "Synchronisation d’imprimante (Moonraker) : une impression qui a duré plus de 48 heures avant la connexion est reprise à sa fin.",
          "Menu contextuel : la question « Déplacer vers la corbeille ? » ne coupe plus ses boutons en anglais, espagnol et français.",
          "Comparaison avec le disque : la mise en évidence des nouveaux fichiers apparaît aussitôt et le bouton garde sa largeur pendant l’exécution.",
          "Réglages : la fenêtre principale et celle des réglages partagent une seule vérification des mises à jour, et changer de canal ne laisse plus un téléchargement de l’ancien canal prêt à installer ; les modifications faites en même temps dans les deux fenêtres sont appliquées dans l’ordre.",
          "La fenêtre des réglages s’ouvre centrée sur la fenêtre principale sur tous les systèmes, et une taille mémorisée qui ne tient pas à l’écran est remplacée par la taille standard.",
          "Filtre créateur : les noms longs sont raccourcis avec une info-bulle ; panneau latéral en densité Confort : les boutons d’action sont en rangées et laissent plus de hauteur au contenu.",
          "Web : retirer un dossier entier du catalogue peut aussi être annulé, et réimporter seul un modèle d’un dossier retiré rétablit ses dossiers.",
          "La page de détail demande confirmation avant qu’un clic sur une collection ne perde des modifications non enregistrées."
        ]
      }
    }
  },
  "0.19.4": {
    "date": "2026-11-29",
    "notes": {
      "en": {
        "new": [],
        "improved": [
          "Trash: after \"Restore all\", entries that could not be restored are listed with the reason (with a pointer to \"Delete permanently\").",
          "The folder trash dialog says the model count includes the models in subfolders."
        ],
        "fixed": [
          "After \"Move to …\" or dropping on a folder, the moved models no longer stay selected."
        ]
      },
      "de": {
        "new": [],
        "improved": [
          "Papierkorb: Nach „Alle wiederherstellen“ werden nicht wiederherstellbare Einträge mit Grund aufgelistet (Hinweis auf „Endgültig löschen“).",
          "Der Ordner-Papierkorb-Dialog nennt, dass die Modellzahl die Modelle in Unterordnern einschließt."
        ],
        "fixed": [
          "Nach „Verschieben nach …“ oder dem Ablegen auf einem Ordner bleiben die verschobenen Modelle nicht mehr ausgewählt."
        ]
      },
      "es": {
        "new": [],
        "improved": [
          "Papelera: tras «Restaurar todo», las entradas que no se pudieron restaurar se listan con el motivo (con referencia a «Eliminar definitivamente»).",
          "El diálogo de la papelera de carpeta indica que el número de modelos incluye los de las subcarpetas."
        ],
        "fixed": [
          "Tras «Mover a …» o soltar sobre una carpeta, los modelos movidos ya no siguen seleccionados."
        ]
      },
      "fr": {
        "new": [],
        "improved": [
          "Corbeille : après « Tout restaurer », les entrées non restaurables sont listées avec le motif (avec renvoi à « Supprimer définitivement »).",
          "La boîte de dialogue de la corbeille de dossier indique que le nombre de modèles inclut ceux des sous-dossiers."
        ],
        "fixed": [
          "Après « Déplacer vers … » ou un dépôt sur un dossier, les modèles déplacés ne restent plus sélectionnés."
        ]
      }
    }
  },
  "0.19.3": {
    "date": "2026-11-29",
    "notes": {
      "en": {
        "new": [],
        "improved": [
          "Web: an upload rejected for exceeding a server limit now says so, and the server log records why a file was rejected."
        ],
        "fixed": [
          "After \"Compare with disk\", the highlight of newly found files and folders works again.",
          "The trash question in the context menu uses the singular for one model."
        ]
      },
      "de": {
        "new": [],
        "improved": [
          "Web: Ein Upload, der ein Serverlimit überschreitet, wird jetzt so benannt, und das Serverlog hält fest, warum eine Datei abgelehnt wurde."
        ],
        "fixed": [
          "Nach „Mit Festplatte abgleichen“ funktioniert die Hervorhebung neu gefundener Dateien und Ordner wieder.",
          "Die Papierkorb-Frage im Kontextmenü verwendet bei einem Modell die Einzahl."
        ]
      },
      "es": {
        "new": [],
        "improved": [
          "Web: una subida rechazada por superar un límite del servidor ahora lo indica, y el registro del servidor anota por qué se rechazó un archivo."
        ],
        "fixed": [
          "Tras «Sincronizar con el disco», vuelve a funcionar el resaltado de los archivos y carpetas nuevos.",
          "La pregunta de la papelera en el menú contextual usa el singular para un modelo."
        ]
      },
      "fr": {
        "new": [],
        "improved": [
          "Web : un envoi refusé parce qu'il dépasse une limite du serveur le dit désormais, et le journal du serveur indique pourquoi un fichier a été refusé."
        ],
        "fixed": [
          "Après « Synchroniser avec le disque », la mise en évidence des fichiers et dossiers nouveaux fonctionne de nouveau.",
          "La question de la corbeille dans le menu contextuel utilise le singulier pour un modèle."
        ]
      }
    }
  },
  "0.19.2": {
    "date": "2026-11-28",
    "notes": {
      "en": {
        "new": [
          "Web server (Docker): KATALOG_TRUSTED_PROXIES now accepts host names such as a Compose service name; the server warns about loopback entries and unresolvable names.",
          "Web: if the interface crashes, the error text is now written to the browser console (F12)."
        ],
        "improved": [
          "The tick box from 20 models on now also applies to the trash in the context menu, the folder trash dialog and the web trash.",
          "If the catalog is too large for the automatic backup before \"Remove from catalog\", nothing is removed and a notice explains why."
        ],
        "fixed": [
          "The clean-up of automatic removal backups deletes only the files it created itself, never other ZIP files in the folder.",
          "The context menu's trash dialog now respects the lock during an import."
        ]
      },
      "de": {
        "new": [
          "Webserver (Docker): KATALOG_TRUSTED_PROXIES nimmt jetzt Hostnamen an, etwa einen Compose-Dienstnamen; der Server warnt vor Loopback-Einträgen und nicht auflösbaren Namen.",
          "Web: Stürzt die Oberfläche ab, steht der Fehlertext jetzt in der Browser-Konsole (F12)."
        ],
        "improved": [
          "Das Häkchen ab 20 Modellen gilt jetzt auch im Papierkorb des Kontextmenüs, im Ordner-Papierkorb-Dialog und im Web-Papierkorb.",
          "Ist der Katalog für die automatische Sicherung vor „Aus Katalog entfernen“ zu groß, wird nichts entfernt, und eine Meldung erklärt es."
        ],
        "fixed": [
          "Die Aufräumregel für die automatischen Sicherungen vor dem Entfernen löscht nur die selbst erzeugten Dateien, nie andere ZIP-Dateien im Ordner.",
          "Der Papierkorb-Dialog des Kontextmenüs beachtet jetzt die Sperre während eines Imports."
        ]
      },
      "es": {
        "new": [
          "Servidor web (Docker): KATALOG_TRUSTED_PROXIES acepta ahora nombres de host, por ejemplo el nombre de un servicio de Compose; el servidor avisa de entradas de loopback y de nombres que no se pueden resolver.",
          "Web: si la interfaz falla, el texto del error se escribe ahora en la consola del navegador (F12)."
        ],
        "improved": [
          "La casilla a partir de 20 modelos se aplica ahora también a la papelera del menú contextual, al diálogo de papelera de carpeta y a la papelera web.",
          "Si el catálogo es demasiado grande para la copia de seguridad automática antes de «Quitar del catálogo», no se quita nada y un aviso lo explica."
        ],
        "fixed": [
          "La limpieza de las copias de seguridad automáticas antes de quitar solo borra los archivos que ella misma creó, nunca otros archivos ZIP de la carpeta.",
          "El diálogo de papelera del menú contextual respeta ahora el bloqueo durante una importación."
        ]
      },
      "fr": {
        "new": [
          "Serveur web (Docker) : KATALOG_TRUSTED_PROXIES accepte désormais des noms d'hôte, par exemple un nom de service Compose ; le serveur signale les entrées de bouclage et les noms non résolubles.",
          "Web : si l'interface plante, le texte de l'erreur est désormais écrit dans la console du navigateur (F12)."
        ],
        "improved": [
          "La case à cocher à partir de 20 modèles s'applique désormais aussi à la corbeille du menu contextuel, à la boîte de dialogue de corbeille de dossier et à la corbeille web.",
          "Si le catalogue est trop volumineux pour la sauvegarde automatique avant « Retirer du catalogue », rien n'est retiré et un avis l'explique."
        ],
        "fixed": [
          "Le nettoyage des sauvegardes automatiques avant retrait ne supprime que les fichiers qu'il a créés lui-même, jamais d'autres fichiers ZIP du dossier.",
          "La boîte de dialogue de corbeille du menu contextuel respecte désormais le verrou pendant un import."
        ]
      }
    }
  },
  "0.19.1": {
    "date": "2026-11-28",
    "notes": {
      "en": {
        "new": [
          "Moving models to the trash can be undone: the notice offers \"Undo\", and Ctrl+Z does the same; the trash has \"Restore all\".",
          "Before \"Remove from catalog\" removes 20 or more models, the desktop app backs up the whole catalog automatically and tells you where the backup is.",
          "The disk comparison no longer stops when a catalog folder was deleted: you can skip it or remove it with its entries."
        ],
        "improved": [
          "Deleting and removing ask more carefully: the number is highlighted, from 20 models a tick box is required, and the hint says what is lost.",
          "The web server warns at start-up about misspelt KATALOG_* variables; the Docker guide has a reverse-proxy example."
        ],
        "fixed": [
          "Ctrl+A in a folder selects only the models of that folder, no longer those of its subfolders.",
          "Preview images that were missing after removing a model are requested again."
        ]
      },
      "de": {
        "new": [
          "„In den Papierkorb“ lässt sich rückgängig machen: Der Hinweis bietet „Rückgängig“ an, Strg+Z tut dasselbe; der Papierkorb hat „Alle wiederherstellen“.",
          "Bevor „Aus Katalog entfernen“ 20 oder mehr Modelle entfernt, sichert die Desktop-App automatisch den ganzen Katalog und nennt den Ablageort.",
          "Der Festplattenabgleich bricht nicht mehr ab, wenn ein Katalogordner gelöscht wurde: Du kannst ihn überspringen oder samt Einträgen entfernen."
        ],
        "improved": [
          "Löschen und Entfernen fragen sorgfältiger: Die Anzahl ist hervorgehoben, ab 20 Modellen ist ein Häkchen nötig, und der Hinweis nennt, was verloren geht.",
          "Der Webserver warnt beim Start vor falsch geschriebenen KATALOG_*-Variablen; die Docker-Anleitung hat ein Reverse-Proxy-Beispiel."
        ],
        "fixed": [
          "Strg+A in einem Ordner markiert nur die Modelle dieses Ordners, nicht mehr die seiner Unterordner.",
          "Vorschaubilder, die nach dem Entfernen eines Modells fehlten, werden erneut angefordert."
        ]
      },
      "es": {
        "new": [
          "Mover modelos a la papelera se puede deshacer: el aviso ofrece «Deshacer» y Ctrl+Z hace lo mismo; la papelera tiene «Restaurar todo».",
          "Antes de que «Quitar del catálogo» elimine 20 o más modelos, la aplicación de escritorio hace una copia de seguridad de todo el catálogo y indica dónde está.",
          "La comparación con el disco ya no se detiene cuando se borró una carpeta del catálogo: puedes omitirla o quitarla con sus entradas."
        ],
        "improved": [
          "Borrar y quitar preguntan con más cuidado: el número aparece resaltado, a partir de 20 modelos hace falta una casilla y el aviso dice qué se pierde.",
          "El servidor web avisa al arrancar de variables KATALOG_* mal escritas; la guía de Docker tiene un ejemplo de proxy inverso."
        ],
        "fixed": [
          "Ctrl+A en una carpeta selecciona solo los modelos de esa carpeta, ya no los de sus subcarpetas.",
          "Las vistas previas que faltaban tras quitar un modelo se vuelven a solicitar."
        ]
      },
      "fr": {
        "new": [
          "Le déplacement de modèles vers la corbeille peut être annulé : l'avis propose « Annuler » et Ctrl+Z fait de même ; la corbeille a « Tout restaurer ».",
          "Avant que « Retirer du catalogue » ne retire 20 modèles ou plus, l'application de bureau sauvegarde automatiquement tout le catalogue et indique où se trouve la sauvegarde.",
          "La comparaison avec le disque ne s'arrête plus lorsqu'un dossier du catalogue a été supprimé : on peut l'ignorer ou le retirer avec ses entrées."
        ],
        "improved": [
          "Supprimer et retirer demandent plus de précautions : le nombre est mis en évidence, une case est requise à partir de 20 modèles et l'avis indique ce qui est perdu.",
          "Le serveur web signale au démarrage les variables KATALOG_* mal écrites ; le guide Docker contient un exemple de proxy inverse."
        ],
        "fixed": [
          "Ctrl+A dans un dossier sélectionne uniquement les modèles de ce dossier, plus ceux de ses sous-dossiers.",
          "Les aperçus manquants après le retrait d'un modèle sont demandés à nouveau."
        ]
      }
    }
  },
  "0.19.0": {
    "date": "2026-11-26",
    "notes": {
      "en": {
        "new": [
          "The web version catches up with the desktop app: import from the server's source folders, restoring a backup, printer connection, folder trash, disk comparison and cleanup, tar uploads, Save as STL and the STEP preview in the web image.",
          "A bundle can hold a single file, and a whole bundle can be moved to another folder (drag it or use Move to).",
          "Save as STL can also write ASCII STL, and Makerworld files get their source link when imported (only with a purely numeric model ID)."
        ],
        "improved": [
          "Rename, move, trash, folders, companion files, disk comparison and backup restore of the desktop app now run on the same core as the web version; nothing changes visibly.",
          "The web server is hardened: a password for large removals, quotas, a start password file instead of a log line, and trusted proxies must be listed explicitly.",
          "Desktop and web refuse concurrent operation on the same catalog."
        ],
        "fixed": [
          "Dragging files out of the catalog into Bambu Studio, OrcaSlicer and editors works on Linux again (known limits: releasing the mouse immediately can still start the drag; a cancel by a GTK3 target can freeze the window).",
          "The window remembers its size and maximized state (also on GNOME/Wayland), and the tray option is found in the settings search under \"Tray\".",
          "A narrow sidebar keeps the name of a missing folder readable; the disk comparison labels new folders as folders."
        ]
      },
      "de": {
        "new": [
          "Die Web-Version schließt zur Desktop-App auf: Import aus den Quellordnern des Servers, Sicherung einspielen, Druckeranbindung, Ordner-Papierkorb, Festplattenabgleich und Bereinigung, tar-Uploads, „Als STL speichern“ und die STEP-Vorschau im Web-Image.",
          "Ein Bündel darf eine einzelne Datei enthalten, und ein ganzes Bündel lässt sich in einen anderen Ordner verschieben (ziehen oder „Verschieben nach“).",
          "„Als STL speichern“ kann auch ASCII-STL schreiben, und Makerworld-Dateien bekommen beim Import ihren Quell-Link (nur bei rein numerischer Modell-ID)."
        ],
        "improved": [
          "Umbenennen, Verschieben, Papierkorb, Ordner, Begleitdateien, Festplattenabgleich und Sicherungs-Wiederherstellung der Desktop-App laufen jetzt auf demselben Kern wie die Web-Version; sichtbar ändert sich nichts.",
          "Der Web-Server ist gehärtet: Passwort bei großen Entfernungen, Obergrenzen, Startpasswort in einer Datei statt im Log, vertraute Proxys müssen ausdrücklich angegeben werden.",
          "Desktop und Web verweigern den gleichzeitigen Betrieb auf demselben Katalog."
        ],
        "fixed": [
          "Das Herausziehen von Dateien aus dem Katalog in Bambu Studio, OrcaSlicer und Editoren funktioniert unter Linux wieder (bekannte Grenzen: Loslassen sofort kann den Zug trotzdem starten; ein Abbruch durch ein GTK3-Ziel kann die Oberfläche einfrieren).",
          "Das Fenster merkt sich Größe und Maximiert-Zustand (auch unter GNOME/Wayland), und die Tray-Option wird in der Einstellungssuche unter „Tray“ gefunden.",
          "Eine schmale Seitenleiste lässt den Namen eines fehlenden Ordners lesbar; der Abgleich nennt neue Ordner „Ordner“."
        ]
      },
      "es": {
        "new": [
          "La versión web se acerca a la aplicación de escritorio: importación desde las carpetas de origen del servidor, restaurar una copia de seguridad, conexión con impresoras, papelera de carpetas, comparación con el disco y limpieza, subidas tar, Guardar como STL y la vista previa STEP en la imagen web.",
          "Un paquete puede contener un solo archivo y un paquete entero se puede mover a otra carpeta (arrastrarlo o usar Mover a).",
          "Guardar como STL también puede escribir STL ASCII, y los archivos de Makerworld reciben su enlace de origen al importarlos (solo con un ID de modelo puramente numérico)."
        ],
        "improved": [
          "Renombrar, mover, papelera, carpetas, archivos asociados, comparación con el disco y restauración de copias de la aplicación de escritorio usan ahora el mismo núcleo que la versión web; no cambia nada visible.",
          "El servidor web está reforzado: contraseña para eliminaciones grandes, límites, contraseña inicial en un archivo en lugar del registro y los proxies de confianza deben indicarse expresamente.",
          "La aplicación de escritorio y el servidor web impiden el uso simultáneo del mismo catálogo."
        ],
        "fixed": [
          "Arrastrar archivos fuera del catálogo hacia Bambu Studio, OrcaSlicer y editores vuelve a funcionar en Linux (límites conocidos: soltar el ratón de inmediato aún puede iniciar el arrastre; una cancelación por un destino GTK3 puede congelar la ventana).",
          "La ventana recuerda su tamaño y su estado maximizado (también en GNOME/Wayland), y la opción de la bandeja se encuentra en la búsqueda de ajustes con «Tray».",
          "Una barra lateral estrecha mantiene legible el nombre de una carpeta que falta; la comparación con el disco llama «carpeta» a las carpetas nuevas."
        ]
      },
      "fr": {
        "new": [
          "La version web rattrape l’application de bureau : import depuis les dossiers sources du serveur, restauration d’une sauvegarde, connexion aux imprimantes, corbeille de dossiers, comparaison avec le disque et nettoyage, envois tar, Enregistrer en STL et l’aperçu STEP dans l’image web.",
          "Un lot peut contenir un seul fichier, et un lot entier peut être déplacé vers un autre dossier (le glisser ou utiliser Déplacer vers).",
          "Enregistrer en STL peut aussi écrire du STL ASCII, et les fichiers Makerworld reçoivent leur lien source à l’import (uniquement avec un ID de modèle purement numérique)."
        ],
        "improved": [
          "Renommer, déplacer, corbeille, dossiers, fichiers associés, comparaison avec le disque et restauration de sauvegarde de l’application de bureau utilisent désormais le même noyau que la version web ; rien ne change visiblement.",
          "Le serveur web est renforcé : mot de passe pour les grandes suppressions, limites, mot de passe initial dans un fichier plutôt que dans le journal, et les proxys de confiance doivent être indiqués explicitement.",
          "L’application de bureau et le serveur web empêchent l’utilisation simultanée du même catalogue."
        ],
        "fixed": [
          "Le glisser de fichiers hors du catalogue vers Bambu Studio, OrcaSlicer et les éditeurs fonctionne de nouveau sous Linux (limites connues : relâcher la souris immédiatement peut quand même lancer le glisser ; une annulation par une cible GTK3 peut figer la fenêtre).",
          "La fenêtre mémorise sa taille et son état agrandi (aussi sous GNOME/Wayland), et l’option de la zone de notification se trouve dans la recherche des réglages sous « Tray ».",
          "Une barre latérale étroite garde lisible le nom d’un dossier manquant ; la comparaison avec le disque nomme « dossier » les nouveaux dossiers."
        ]
      }
    }
  },
  "0.18.7": {
    "date": "2026-11-22",
    "notes": {
      "en": {
        "new": [],
        "improved": [],
        "fixed": [
          "Minimize to tray works again: the window stays hidden instead of the app quitting.",
          "Ctrl+A in the log preview of the problem report selects only the log text."
        ]
      },
      "de": {
        "new": [],
        "improved": [],
        "fixed": [
          "„In den Tray minimieren“ funktioniert wieder: Das Fenster bleibt versteckt, statt dass die App beendet wird.",
          "Strg+A in der Protokoll-Vorschau des Problemberichts markiert nur den Protokolltext."
        ]
      },
      "es": {
        "new": [],
        "improved": [],
        "fixed": [
          "Minimizar a la bandeja funciona de nuevo: la ventana permanece oculta en lugar de cerrar la aplicación.",
          "Ctrl+A en la vista previa del registro del informe de problemas selecciona solo el texto del registro."
        ]
      },
      "fr": {
        "new": [],
        "improved": [],
        "fixed": [
          "La réduction dans la zone de notification fonctionne de nouveau : la fenêtre reste masquée au lieu de quitter l'application.",
          "Ctrl+A dans l'aperçu du journal du rapport de problème ne sélectionne que le texte du journal."
        ]
      }
    }
  },
  "0.18.6": {
    "date": "2026-11-22",
    "notes": {
      "en": {
        "new": [],
        "improved": [],
        "fixed": [
          "The What’s new window appears again after an update."
        ]
      },
      "de": {
        "new": [],
        "improved": [],
        "fixed": [
          "Das Fenster „Neuigkeiten“ erscheint nach einem Update wieder."
        ]
      },
      "es": {
        "new": [],
        "improved": [],
        "fixed": [
          "La ventana «Novedades» vuelve a aparecer después de una actualización."
        ]
      },
      "fr": {
        "new": [],
        "improved": [],
        "fixed": [
          "La fenêtre « Nouveautés » s’affiche de nouveau après une mise à jour."
        ]
      }
    }
  },
  "0.18.5": {
    "date": "2026-11-22",
    "notes": {
      "en": {
        "new": [
          "New app icon."
        ],
        "improved": [
          "Consistent wording: “Remove from catalog” keeps the file, “Move to trash” removes it.",
          "The help dialog lists F5, F2 and the sidebar keys; Enter confirms the restock popover; view buttons report their state to screen readers.",
          "Interface settings are saved in a file in the app data folder."
        ],
        "fixed": []
      },
      "de": {
        "new": [
          "Neues App-Icon."
        ],
        "improved": [
          "Einheitliche Begriffe: „Aus Katalog entfernen“ lässt die Datei liegen, „In den Papierkorb“ entfernt sie.",
          "Der Hilfedialog nennt F5, F2 und die Tasten der Seitenleiste; Enter bestätigt das Nachbestell-Fenster; Ansichtsknöpfe melden Screenreadern ihren Zustand.",
          "Die Oberflächen-Einstellungen werden in einer Datei im Datenordner der App gespeichert."
        ],
        "fixed": []
      },
      "es": {
        "new": [
          "Nuevo icono de la aplicación."
        ],
        "improved": [
          "Textos coherentes: «Quitar del catálogo» conserva el archivo, «Mover a la papelera» lo elimina.",
          "El diálogo de ayuda incluye F5, F2 y las teclas de la barra lateral; Intro confirma la ventana de reposición; los botones de vista indican su estado a los lectores de pantalla.",
          "Los ajustes de la interfaz se guardan en un archivo en la carpeta de datos de la aplicación."
        ],
        "fixed": []
      },
      "fr": {
        "new": [
          "Nouvelle icône de l’application."
        ],
        "improved": [
          "Libellés cohérents : « Retirer du catalogue » conserve le fichier, « Mettre à la corbeille » le supprime.",
          "La fenêtre d’aide mentionne F5, F2 et les touches de la barre latérale ; Entrée valide la fenêtre de réassort ; les boutons d’affichage indiquent leur état aux lecteurs d’écran.",
          "Les réglages de l’interface sont enregistrés dans un fichier du dossier de données de l’application."
        ],
        "fixed": []
      }
    }
  },
  "0.18.4": {
    "date": "2026-11-18",
    "notes": {
      "en": {
        "new": [
          "Apply nozzle and bed temperatures to all filament spools in a group when editing a spool."
        ],
        "improved": [],
        "fixed": [
          "Preview images rendered by older versions with flat lighting are rendered again once."
        ]
      },
      "de": {
        "new": [
          "Düsen- und Betttemperaturen beim Bearbeiten auf alle Filamentspulen einer Gruppe übertragen."
        ],
        "improved": [],
        "fixed": [
          "Vorschaubilder aus älteren Versionen mit flacher Beleuchtung werden einmal neu gerendert."
        ]
      },
      "es": {
        "new": [
          "Aplicar las temperaturas de boquilla y cama a todas las bobinas de filamento de un grupo al editar una bobina."
        ],
        "improved": [],
        "fixed": [
          "Las vistas previas generadas por versiones anteriores con iluminación plana se vuelven a generar una vez."
        ]
      },
      "fr": {
        "new": [
          "Appliquer les températures de buse et de plateau à toutes les bobines de filament d’un groupe lors de la modification."
        ],
        "improved": [],
        "fixed": [
          "Les aperçus générés par d’anciennes versions avec un éclairage plat sont régénérés une fois."
        ]
      }
    }
  },
  "0.18.3": {
    "date": "2026-11-17",
    "notes": {
      "de": {
        "new": [
          "Das Farbschema Weiß ist wieder wählbar (Einstellungen → Darstellung).",
          "Dieses Fenster zeigt dir nach einem Update die Neuigkeiten."
        ],
        "improved": [],
        "fixed": []
      },
      "en": {
        "new": [
          "The White color scheme is available again (Settings → Appearance).",
          "This window shows you what’s new after an update."
        ],
        "improved": [],
        "fixed": []
      },
      "es": {
        "new": [
          "El esquema de color Blanco vuelve a estar disponible (Ajustes → Apariencia).",
          "Esta ventana muestra las novedades después de una actualización."
        ],
        "improved": [],
        "fixed": []
      },
      "fr": {
        "new": [
          "Le thème Blanc est de nouveau disponible (Paramètres → Apparence).",
          "Cette fenêtre présente les nouveautés après une mise à jour."
        ],
        "improved": [],
        "fixed": []
      }
    }
  },
  "0.18.2": {
    "date": "2026-11-17",
    "notes": {
      "de": { "new": ["Bei jeder Filamentspule lassen sich Düsentemperatur (von–bis) und optional die Druckbetttemperatur festhalten; die Lagertabelle zeigt die Düsentemperatur."], "improved": [], "fixed": [] },
      "en": { "new": ["Each filament spool can store a nozzle temperature range and, optionally, a bed temperature range; the inventory table shows the nozzle temperature."], "improved": [], "fixed": [] },
      "es": { "new": ["Cada bobina de filamento puede guardar un rango de temperatura de boquilla y, opcionalmente, de la cama; la tabla de inventario muestra la temperatura de boquilla."], "improved": [], "fixed": [] },
      "fr": { "new": ["Chaque bobine de filament peut enregistrer une plage de température de buse et, en option, du plateau ; le tableau du stock affiche la température de buse."], "improved": [], "fixed": [] }
    }
  },
  "0.18.1": {
    "date": "2026-11-16",
    "notes": {
      "de": {
        "new": [
          "Das Farbschema Hell heißt jetzt Sand.",
          "Das neue Farbschema Schiefer lässt sich manuell auswählen."
        ],
        "improved": [],
        "fixed": []
      },
      "en": {
        "new": [
          "The Light color scheme is now called Sand.",
          "The new Slate color scheme can be selected manually."
        ],
        "improved": [],
        "fixed": []
      },
      "es": {
        "new": [
          "El esquema de color Claro ahora se llama Arena.",
          "El nuevo esquema de color Pizarra se puede seleccionar manualmente."
        ],
        "improved": [],
        "fixed": []
      },
      "fr": {
        "new": [
          "Le thème Clair s’appelle désormais Sable.",
          "Le nouveau thème Ardoise peut être sélectionné manuellement."
        ],
        "improved": [],
        "fixed": []
      }
    }
  }
};
