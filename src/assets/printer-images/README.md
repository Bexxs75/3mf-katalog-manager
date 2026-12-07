# Bundled printer pictures (none yet)

Rules for this folder:

- Only pictures with a **written permission** of the rights holder (manufacturer) may be added. Without it, nothing goes here.
- The file name is the `imageId`: `<imageId>.webp`. The same id is set as `imageId` on the template in
  `src/data/printerTemplates.json` (source list key `bild_id` for `tools/gen_printer_templates.py`).
- Every picture needs an entry in `src/data/imageCredits.json` with the same `imageId`, plus manufacturer,
  source and license/permission. A test fails if a picture has no entry or an entry has no picture.
- WebP only, longer edge at most 640 px.
- Pictures stay unmodified except for resizing; nothing is added for models without permission.
