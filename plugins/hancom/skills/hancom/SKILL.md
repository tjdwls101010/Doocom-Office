---
name: hancom
description: >-
  Make and change Hancom Office (한/글) documents, HWPX or HWP: write a report, plan, official letter or minutes from notes or a manuscript, fill in a form someone sent, change parts of an existing document, write new content in the look of another document, take the pictures out of one, or convert between HWP and HWPX.
  Use it whenever the result is to be a 한/글 file, even when the user only says 한글 문서 or names no format while working on one.
  Typical requests include 한글 문서로 만들어줘, hwp로 저장, hwpx, 한컴 문서, 한글로 보고서 써줘, 공문 써줘, 회의록 만들어줘, 이 한글 양식 채워줘, 이 한글 파일 서식대로 써줘, 한글 문서 표만 고쳐줘, hwp로 변환.
  Not for only reading, searching or summarizing such files, or for Word, PowerPoint, Excel or PDF output.
---

# hancom

`doocom` reads, edits, draws and converts HWP and HWPX, and its `--help` is enough to use it. It is on PATH or inside the app, at `/Applications/Doocom Office.app/Contents/Helpers/doocom`; releases are at https://github.com/tjdwls101010/Doocom-Office/releases.

Deliver HWPX unless the user asks for HWP.

## The look of a new document

A document built up from a blank page comes out correct and bare. `doocom` carries finished templates that `document.start` lays into a new document, and the ones for reports and plans share one set of fonts, colours and tables, so documents made from them look related. The long work report holds every element of that set, each with a line saying when it is used: when the content needs an organisation chart, a timeline or a comparison that a shorter template lacks, start from the long one and delete what goes unused. The numbers inside its charts cannot be edited, so a chart left in still shows the template's own figures.

The sentences inside a template say how to write that part. They are not content, and one left behind reads as a mistake to whoever receives the document.

A form, a model document or an existing file the user gives has its own look, and that one holds instead.

A kind of document whose form is set by rule or custom, such as an official letter (공문), a contract or minutes, follows that custom in its look as well as its structure. Its readers expect plain black text, and report colours and highlights look out of place to them.

## What the drawing does not settle

`doocom render` is the only view of the result you have. It breaks lines and pages the way Hancom does in most documents, not all, and text you wrote has never been laid out by Hancom itself. So a page count, a table kept on one page and the page numbers typed into a contents page hold only once the user has seen them in their own Hancom.

The Hancom viewer and Doocom Office are where the user reads their own documents. Opening a file there takes over their screen, and quitting or killing either closes what they had open.
