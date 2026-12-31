# Seguridad

## Informar de una vulnerabilidad

No abras un issue público. Usa **Security → Report a vulnerability** en este repositorio (aviso privado de GitHub).
Incluye la versión afectada, los pasos para reproducirlo y el impacto.

- Acuse de recibo: en un plazo de 7 días.
- Corrección: según la gravedad (crítica 48 h · alta 7 días · media 30 días), coordinando la publicación del arreglo
  y del aviso.

## Versiones con soporte

Solo la última versión publicada recibe correcciones de seguridad.

## Qué puede hacer con tu token

- Leer, con `GET`, y una lista cerrada de acciones que siempre se confirman antes: fusionar, aprobar, pedir cambios,
  comentar, cerrar, reabrir o crear un pull request, y relanzar o cancelar una ejecución de Actions.
- No hay borrados ni cambios de ajustes, permisos o protección de ramas. Una acción no se repite sola, tampoco si GitHub
  no contesta: se dice que no se sabe si se ha hecho. Al fusionar o aprobar se comprueba antes que el commit y la rama de
  destino siguen siendo los que se veían.
- En los repositorios con etiqueta «trabajo» o «cliente» no se puede actuar salvo que se active en Ajustes.
- Un token clásico con `repo` da a quien lo tenga escritura en todo lo que tú alcanzas. Se guarda solo en el llavero y
  solo viaja a `api.github.com`. Ponle caducidad; si solo quieres mirar, usa uno *fine-grained* de solo lectura.

## Alcance

Fuera de alcance: ataques que requieren acceso físico o una cuenta ya comprometida, y vulnerabilidades de
dependencias sin un camino de explotación en este proyecto (repórtalas también al proyecto de origen).

---

**English:** please do not open a public issue; use *Security → Report a vulnerability*.
