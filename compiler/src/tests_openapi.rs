//! `api Name from "spec.json"`: an OpenAPI file made into shapes and fns (`openapi.rs`), and
//! what is refused.

use crate::build::{api_expand, compile, Mode};
use std::path::PathBuf;

const SPEC: &str = r##"{
  "openapi": "3.0.3",
  "info": {"title": "Pets", "version": "1"},
  "servers": [{"url": "https://pets.example/v1"}],
  "paths": {
    "/pets": {
      "get": {"operationId": "listPets", "parameters": [{"name": "limit", "in": "query", "schema": {"type": "integer"}}],
        "responses": {"200": {"description": "", "content": {"application/json": {"schema": {"type": "array", "items": {"$ref": "#/components/schemas/Pet"}}}}}}},
      "post": {"operationId": "addPet", "requestBody": {"required": true, "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Pet"}}}},
        "responses": {"201": {"description": "", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Pet"}}}},
          "default": {"description": "", "content": {"application/json": {"schema": {"type": "object", "properties": {"detail": {"type": "string"}}}}}}}}
    },
    "/pets/{petId}": {
      "get": {"operationId": "getPet", "parameters": [{"name": "petId", "in": "path", "required": true, "schema": {"type": "string"}}],
        "responses": {"200": {"description": "", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Pet"}}}}}}
    },
    "/broken": {
      "get": {"operationId": "broken", "responses": {"200": {"description": "", "content": {"application/json": {"schema": {"$ref": "#/components/schemas/Nothing"}}}}}}
    }
  },
  "components": {"schemas": {
    "Pet": {"type": "object", "required": ["id", "name"], "properties": {"id": {"type": "string"}, "name": {"type": "string"}, "tag": {"type": "string", "nullable": true}, "kind": {"oneOf": [{"type": "string"}, {"type": "number"}]}, "parent": {"$ref": "#/components/schemas/Pet"}}},
    "Unused": {"type": "object", "properties": {"x": {"type": "string"}}}
  }}
}"##;

/// A folder with the spec and an app of this source; the app's path.
fn app(name: &str, src: &str, spec: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mote-openapi-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pets.json"), spec).unwrap();
    std::fs::write(dir.join("app.mote"), src).unwrap();
    dir.join("app.mote")
}

fn said(path: &PathBuf) -> String {
    match compile(path, Mode::Single) {
        Ok(_) => String::new(),
        Err(e) => e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"),
    }
}

const USES: &str = "server fn go(): number\n  let ps = petsListPets({limit: 2})?\n  let p = petsGetPet(\"a\")?\n  let made = petsAddPet({id: \"b\", name: \"Rex\", tag: none, kind: none, parent: none})?\n  return ps.length + p.name.length + made.id.length\ntext \"x\"\n";

#[test]
fn an_openapi_file_is_shapes_and_typed_fns_of_only_what_is_named() {
    let src = format!("api Pets from \"./pets.json\" only [\"listPets\", \"getPet\", \"addPet\"]\n  auth bearer secret(\"PETS_KEY\")\n  header \"pets-version\" \"1\"\n{USES}");
    let path = app("made", &src, SPEC);
    assert_eq!(said(&path), "");
    let made = api_expand(&path, None).unwrap();
    assert!(made.contains("fn petsListPets(options: PetsListPetsOptions): PetsPet[]"), "{made}");
    assert!(made.contains("fn petsGetPet(petId: string): PetsPet"), "{made}");
    assert!(made.contains("fn petsAddPet(body: PetsPet): PetsPet"), "{made}");
    assert!(
        made.contains(
            "shape PetsPet\n  id: string\n  name: string\n  tag: string?\n  kind: json\n  parent: PetsPet?\n"
        ),
        "{made}"
    );
    // (What no operation named reaches is not written; nor is an operation left out.)
    assert!(!made.contains("Unused") && !made.contains("petsBroken"), "{made}");
    assert!(made.contains("env(\"PETS_API\") != \"\" ? env(\"PETS_API\") : \"https://pets.example/v1\""), "{made}");
    assert!(
        made.contains("auth: {bearer: secret(\"PETS_KEY\")}") && made.contains("sent[\"pets-version\"] = \"1\""),
        "{made}"
    );
    assert!(made.contains("retries: method == \"GET\" ? 2 : 0"), "{made}");
    // (The service's error, as the file describes it.)
    assert!(made.contains("let said = a.json?.detail"), "{made}");
    // A call of the wrong type is said where it is written.
    let path = app("typed", &format!("api Pets from \"./pets.json\" only [\"getPet\"]\nserver fn go(): string\n  return petsGetPet(3)?.nme\ntext \"x\"\n"), SPEC);
    let no = said(&path);
    assert!(no.contains("H067]") && no.contains("PetsPet has no field `nme`"), "{no}");
}

#[test]
fn a_file_that_is_wrong_and_an_operation_it_has_not_are_said() {
    let no = said(&app("missing", "api Pets from \"./nope.json\"\ntext \"x\"\n", SPEC));
    assert!(no.contains("H322]: can't read the OpenAPI file `./nope.json`"), "{no}");
    let no = said(&app("notjson", "api Pets from \"./pets.json\"\ntext \"x\"\n", "{\"openapi\": "));
    assert!(no.contains("H322]: the OpenAPI file is not JSON"), "{no}");
    let no = said(&app("swagger", "api Pets from \"./pets.json\"\ntext \"x\"\n", "{\"swagger\": \"2.0\"}"));
    assert!(no.contains("H322]: that file is not OpenAPI 3"), "{no}");
    let no = said(&app("op", &format!("api Pets from \"./pets.json\" only [\"listPet\", \"getPet\"]\n{USES}"), SPEC));
    assert!(
        no.contains("H323]: the OpenAPI file of `api Pets` has no operation `listPet` (did you mean `listPets`?)"),
        "{no}"
    );
    let no = said(&app("ref", "api Pets from \"./pets.json\" only [\"broken\"]\ntext \"x\"\n", SPEC));
    assert!(no.contains("H324]: `$ref: #/components/schemas/Nothing` points at nothing in the file"), "{no}");
    let no = said(&app("lines", &format!("api Pets from \"./pets.json\" only [\"getPet\"]\n  auth cookie \"x\"\n  wibble 3\n  header x-a 1\ntext \"x\"\n"), SPEC));
    assert!(no.contains("H325]: in `api Pets`, `auth cookie` is not a way to sign in"), "{no}");
    assert!(no.contains("H325]: in `api Pets`, `wibble 3` is not a line an api has"), "{no}");
    assert!(no.contains("H325]: in `api Pets`, `header` takes a header's name in quotes"), "{no}");
    let bare = SPEC.replace("\"servers\": [{\"url\": \"https://pets.example/v1\"}],", "");
    let no = said(&app("base", "api Pets from \"./pets.json\" only [\"getPet\"]\ntext \"x\"\n", &bare));
    assert!(no.contains("H325]: `api Pets`: the file names no server, and no `base` line says where it is"), "{no}");
    assert_eq!(said(&app("based", "api Pets from \"./pets.json\" only [\"getPet\"]\n  base \"https://p.example\"\nserver fn go(): string\n  return petsGetPet(\"a\")?.name\ntext \"x\"\n", &bare)), "");
}
