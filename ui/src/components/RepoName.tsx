/**
 * El nombre de un repositorio. Con un solo propietario a la vista no se repite en cada fila, pero sigue en el nombre
 * accesible.
 */
import { useOwner } from '../features/owner/scope';

export function RepoName({ owner, name }: { owner: string; name: string }) {
  const { owners, selected } = useOwner();
  return owners.length === 1 || selected !== '' ? (
    <>
      <span className="visually-hidden">{`${owner}/`}</span>
      {name}
    </>
  ) : (
    <>{`${owner}/${name}`}</>
  );
}
