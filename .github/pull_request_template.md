## Qué cambia y por qué

<!-- Enlaza el issue: Closes #123 -->

## Tipo
- [ ] feat · [ ] fix · [ ] refactor · [ ] docs · [ ] chore/ci/deps · [ ] cambio incompatible (!)

## Cómo se probó
<!-- Órdenes ejecutadas y resultado. -->

## Lista
- [ ] Rama y base correctas (feature/bugfix/chore → develop · release/hotfix → main)
- [ ] Cada commit lleva `Signed-off-by` ([DCO](https://developercertificate.org/), `git commit -s`)
- [ ] Pruebas añadidas o actualizadas
- [ ] Sin secretos, correos ni datos personales, de empresas o de clientes en el diff
- [ ] Documentación actualizada si aplica
- [ ] Cambio sensible (tokens, permisos, CSP, CI, dependencias nuevas) revisado como tal

## Definición de hecho: Rust y Tauri
<!-- Marca solo lo verificado; escribe «no aplica» cuando corresponda. -->
- [ ] `cargo fmt --check` y `clippy -D warnings` en verde, sin `#[allow]` injustificados
- [ ] `cargo test --workspace --locked` en verde; lógica nueva de dominio y aplicación con pruebas
- [ ] Sin `unwrap`, `println!` ni `dbg!` nuevos en producción; errores con tipo y contexto
- [ ] Nada bloquea el runtime ni el hilo principal; ninguna guarda retenida en `.await`
- [ ] Toda tarea tiene dueño y cancelación; canales acotados; E/S externa con timeout
- [ ] Muestreo sin duplicar, que se frena o pausa con la ventana oculta
- [ ] Streaming por Channel, payloads acotados, suscripciones liberadas
- [ ] Cada comando nuevo en `invoke_handler`, `build.rs` y capability, con entradas validadas; CSP sin relajar
- [ ] SQLite: lotes en transacción, parámetros enlazados, índices comprobados, migración probada
- [ ] Sin clones ni `collect` innecesarios en rutas periódicas
- [ ] Dependencias nuevas justificadas, con *features* mínimas y `cargo deny check` en verde
- [ ] Probado en un build release (incluida la CSP)
- [ ] Si toca rendimiento: medidas de antes y después

## Definición de hecho: interfaz
- [ ] `tsc -b`, lint, formato, pruebas y build en verde
- [ ] Sin `any` nuevos; todo dato externo validado
- [ ] Sin efectos para derivar estado o reaccionar a eventos; sin estado duplicado
- [ ] Claves estables; suscripciones, temporizadores y peticiones se limpian o cancelan
- [ ] Los datos frecuentes re-renderizan solo lo que cambia
- [ ] Listas sin tamaño acotado virtualizadas o paginadas
- [ ] Datos remotos con caché y `staleTime` explícito; estados de carga, error y vacío
- [ ] Rutas y dependencias pesadas en carga diferida; peso de cada dependencia nueva justificado
- [ ] Estilos solo con tokens; animaciones con `transform`/`opacity` y movimiento reducido
- [ ] Teclado, foco, nombres accesibles y contraste comprobados en todos los temas
- [ ] Sin HTML sin sanear ni secretos en el cliente; CSP y permisos sin relajar
- [ ] La lógica nueva tiene pruebas y reutiliza componentes y hooks existentes
- [ ] Probado empaquetado en WebKitGTK
