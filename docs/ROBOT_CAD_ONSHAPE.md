# Importing a robot from Onshape

Fieldlab reads your robot assembly straight from Onshape: the parts, the mates and their limits, gear and rack relations, materials and masses. It keeps a copy on your computer. After that, matches and the bench never contact Onshape.

This was written against Onshape's published API description (revision v17, December 27, 2026) and tested against a stand-in server only. It has not been run against a real Onshape account yet.

## 1. Make an API key

1. In Onshape, open your account menu, then My account, then Developer. For an enterprise or classroom, an administrator uses the same page in the enterprise or classroom settings.
2. Create an API key. Give it only the permission to **read your documents**. Onshape's API description says that is enough for importing an assembly by its link. If Onshape still refuses to export the STEP file of someone else's document, make your own copy of the document in Onshape and import that.
3. For SolidWorks Pack and Go files, the key also needs permission to **write to** and **delete** your documents. If you only do this once, make a second key for it and delete that key afterwards.
4. Onshape shows the secret key once. Paste both keys into Fieldlab.

A key works on the address it was made on. A key from `cad.onshape.com` does not work on `yourteam.onshape.com`, or the other way round.

The app keeps the keys in your computer's keychain. The command line reads them from `ONSHAPE_ACCESS_KEY` and `ONSHAPE_SECRET_KEY`. They are sent only to the Onshape address in your link, over HTTPS, and never appear in projects, logs or error messages. Onshape says that some of its answers point to another of its own servers. If that happens, Fieldlab goes there with a signature that holds the access key but not the secret key, as Onshape's guide describes. It follows no link to a server outside `onshape.com`. If a key leaks, delete it on the same Onshape page and it stops working.

## 2. Copy the link

Open the **assembly** tab and copy the whole address from the browser. It looks like `https://cad.onshape.com/documents/.../w/.../e/...`. If the assembly has configurations, choose one first. It is part of the address.

- A Part Studio has no mates, so it cannot be imported.
- A link with `/w/` is the design as it is now. A link with `/v/` is a named version, which never changes. A link with `/m/` is a past state, which Onshape cannot export.

For the best result:

- Mate the parts that move with a Revolute, Slider or Cylindrical mate, and give arms and elevators limits. Limits typed as numbers with units are read. Limits that use a variable are not, and the import says so.
- Give parts a material, or type in a mass for bought parts such as motors.

## 3. How many API calls it uses

Onshape allows a fixed number of API calls a year. On December 27, 2026 its limits page listed 2,500 per user for free, standard and student accounts, 2,500 per company for educator accounts, and more for professional and enterprise ones. Calls that Onshape refuses do not count.

| Step | Calls |
|---|---|
| Assembly with its mates | 1 |
| Mate limits | 1 for each different assembly or subassembly with moving mates, at most 30, then 1 for where the mates stand |
| Materials and part numbers | 1 |
| Masses | 1 for each different Part Studio, version and configuration, at most 60 |
| STEP file | 1 to start, 1 to download, and 1 each time Fieldlab checks whether it is ready |

Checks start two seconds apart and slow down to one every 30 seconds, so a five minute conversion takes about 15. A robot drawn in ten Part Studios uses roughly 25 calls. One full of vendor parts can use over 100. The import reports the number it used.

If a robot has more than 60 Part Studios, those with the most parts come first. Other parts, and bolts from Onshape's standard content, get a mass from their volume and material.

If the year's calls run out, export a STEP file from Onshape and import that. It uses no calls, but has no mates.

## 4. What is sent, and when

**Importing by link** uploads nothing. Fieldlab asks for the assembly and for a STEP export. The export is not added to your document.

**Importing a SolidWorks Pack and Go zip** uploads the whole zip, with every part in it, to your own Onshape account. Onshape converts it, Fieldlab reads it back, and then deletes the document it made unless you asked to keep it. In order:

1. Fieldlab checks the zip on your computer.
2. It makes an empty document called "Fieldlab import (temporary)" and asks for it to be private.
3. If Onshape will only make a public document, which is how free accounts work, it stops. Nothing has been uploaded. It goes on only if you said a public document is all right. **Anyone can find and copy a public document until it is deleted**, so do not do this with a design you want to keep to yourself.
4. It uploads the zip, waits for the conversion, imports the assembly and deletes the document.

If something fails or you cancel, the document is still deleted. If that fails too, the message says where it is so that you can delete it yourself. If the connection breaks at the moment the document is made, Fieldlab cannot know its address, and the message gives you the name to look for.

**Mates are lost** this way, because Onshape does not read SolidWorks mates. You set up the joints in Fieldlab. To keep the mates, use the SolidWorks exporter instead. A STEP file from SolidWorks gives the same result as Pack and Go and uploads nothing.

To make the zip in SolidWorks: File, Pack and Go, tick "Flatten to single folder" and save to a zip file. Give it exactly the same name as the top assembly (`Robot.SLDASM` goes in `Robot.zip`). Onshape needs that.

## 5. What does not come across

- Tangent and width mates, and mates that Onshape shows with an error.
- Mates to a layout sketch, unless the sketch is fixed or fastened to the origin. Then the part counts as held to the ground, or to its subassembly if the sketch is in one.
- Copies made by an assembly pattern whose original is itself a pattern copy. Give those their own mates in Onshape.
- Which part is fixed inside a subassembly. Onshape does not say, so a mate to the subassembly as a whole goes to the part fastened to its origin, or else to its first part.
- Suppressed parts and mates. Hidden parts do come across.

The import lists how many of each it left out.

Limits are measured from the pose the robot is drawn in, so an arm drawn halfway up can have limits of -40° and +50°. A part copied by an assembly pattern gets a copy of the mates of the part it was copied from.
