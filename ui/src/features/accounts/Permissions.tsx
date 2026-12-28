import { PERMISSIONS } from './permissions';
import styles from './Accounts.module.css';

export function Permissions() {
  return (
    <ul className={styles['permissions']}>
      {PERMISSIONS.map((permission) => (
        <li key={permission} className={styles['permission']}>
          {permission}
        </li>
      ))}
    </ul>
  );
}
