# PrusaLink fixtures (Prusa MK4S, PrusaLink 2.0.0)

Real answers from an anonymous printer test (received 20 Dec 2026, firmware 9.2.0+17496). Serial number removed by the tester; the contact address of the report is not part of these files.
Notes for a later parser:
- Detect with `version.text == "PrusaLink"`.
- After a print the printer stays in `FINISHED` (not `IDLE`), and the job is gone (`status_after_job`); a finished print can only be seen as the change PRINTING to FINISHED.
- `job.file.name` is a short 8.3 style name, `display_name` is the real one; `job.file.size` is 0, the size is in the file metadata.
- No filament length, weight or material in job or file metadata of this test; the usage must come from the print file or the slicer project.
- Not covered: cancelled or paused print, MMU, login.
There is no parser and no test yet: the PrusaLink integration is planned.
