//! Lo que la CLI lee de la persona: el token y las confirmaciones.

use std::io::{self, BufRead, IsTerminal, Write};
use std::os::fd::AsFd;

use pluton_application::{MAX_KEY, SecretString};
use pluton_domain::account::{MAX_TOKEN_LENGTH as MAX_TOKEN, is_token_shaped};
use rustix::io::Errno;
use rustix::termios::{
    LocalModes, OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcsetattr,
};

/// Por qué no hay token. Nunca lleva lo leído.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    Cancelled,
    Empty,
    Invalid,
    Unreadable,
}

pub trait Input {
    fn is_terminal(&self) -> bool;

    /// Lee un token: de un terminal, sin eco; si no, toda la entrada.
    ///
    /// # Errors
    ///
    /// Si se cancela, no se puede leer o lo leído no puede ser un token.
    fn token(&mut self, prompt: &mut dyn Write) -> Result<SecretString, InputError>;

    /// Como [`Self::token`], para la clave de un proveedor de IA, que puede ser más larga.
    ///
    /// # Errors
    ///
    /// Los de [`Self::token`].
    fn api_key(&mut self, prompt: &mut dyn Write) -> Result<SecretString, InputError> {
        self.token(prompt)
    }

    /// Una respuesta afirmativa («s» o «sí»).
    fn confirm(&mut self) -> bool;
}

/// La entrada estándar.
pub struct StdinInput;

impl Input for StdinInput {
    fn is_terminal(&self) -> bool {
        io::stdin().is_terminal()
    }

    fn token(&mut self, prompt: &mut dyn Write) -> Result<SecretString, InputError> {
        // Se lee del descriptor, sin el búfer de `Stdin`: no queda ninguna copia en él.
        read_token(&io::stdin(), prompt)
    }

    fn api_key(&mut self, prompt: &mut dyn Write) -> Result<SecretString, InputError> {
        read_secret::<{ MAX_KEY + 3 }>(&io::stdin(), prompt, "Clave de API (no se muestra): ")
    }

    fn confirm(&mut self) -> bool {
        let mut answer = String::new();
        io::stdin().lock().read_line(&mut answer).is_ok() && is_yes(&answer)
    }
}

fn is_yes(answer: &str) -> bool {
    matches!(answer.trim().to_lowercase().as_str(), "s" | "si" | "sí")
}

/// Deja un terminal sin eco ni edición de línea, y lo restaura al soltarlo. Sin `ISIG`, Ctrl-C llega como un byte y
/// no puede matar el proceso con el terminal a medias.
struct Silenced<F: AsFd> {
    terminal: F,
    original: Termios,
}

impl<F: AsFd> Silenced<F> {
    fn new(terminal: F) -> Result<Self, Errno> {
        let original = tcgetattr(&terminal)?;
        let mut silent = original.clone();
        silent.local_modes.remove(
            LocalModes::ECHO
                | LocalModes::ECHONL
                | LocalModes::ICANON
                | LocalModes::ISIG
                | LocalModes::IEXTEN,
        );
        silent.special_codes[SpecialCodeIndex::VMIN] = 1;
        silent.special_codes[SpecialCodeIndex::VTIME] = 0;
        tcsetattr(&terminal, OptionalActions::Drain, &silent)?;
        Ok(Self { terminal, original })
    }
}

impl<F: AsFd> Drop for Silenced<F> {
    fn drop(&mut self) {
        // No hay nada mejor que hacer si falla.
        tcsetattr(&self.terminal, OptionalActions::Drain, &self.original).ok();
    }
}

/// Lee un token de `source`. Si es un terminal, escribe la petición en `prompt` y no muestra lo tecleado.
///
/// # Errors
///
/// Si se cancela, no se puede leer o lo leído no puede ser un token.
pub fn read_token(source: &impl AsFd, prompt: &mut dyn Write) -> Result<SecretString, InputError> {
    let label = "Token de solo lectura (no se muestra): ";
    read_secret::<{ MAX_TOKEN + 3 }>(source, prompt, label)
}

/// Un secreto de una sola palabra que cabe en `N - 3` bytes.
fn read_secret<const N: usize>(
    source: &impl AsFd,
    prompt: &mut dyn Write,
    label: &str,
) -> Result<SecretString, InputError> {
    if !rustix::termios::isatty(source) {
        return collect::<N>(source, false);
    }
    let silenced = Silenced::new(source.as_fd()).map_err(|_| InputError::Unreadable)?;
    // La petición va después de quitar el eco: nada de lo que se teclee al verla se muestra.
    write!(prompt, "{label}")
        .and_then(|()| prompt.flush())
        .map_err(|_| InputError::Unreadable)?;
    let secret = collect::<N>(source, true);
    drop(silenced);
    writeln!(prompt).ok();
    secret
}

/// Byte a byte sobre un búfer de tamaño fijo, que se borra al acabar.
fn collect<const N: usize>(source: &impl AsFd, terminal: bool) -> Result<SecretString, InputError> {
    let mut buffer = Buffer([0; N]);
    let mut length = 0_usize;
    loop {
        let mut byte = [0];
        match rustix::io::read(source, &mut byte[..]) {
            Ok(0) => break,
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(_) => return Err(InputError::Unreadable),
        }
        match byte[0] {
            // Ctrl-C, y Ctrl-D sin nada escrito.
            3 if terminal => return Err(InputError::Cancelled),
            4 if terminal && length == 0 => return Err(InputError::Cancelled),
            // Intro o Ctrl-D.
            b'\r' | b'\n' | 4 if terminal => break,
            // Borrar y Ctrl-U.
            8 | 127 if terminal => length = length.saturating_sub(1),
            21 if terminal => length = 0,
            value => {
                *buffer.0.get_mut(length).ok_or(InputError::Invalid)? = value;
                length += 1;
            }
        }
    }
    let token = buffer.0[..length].trim_ascii();
    if token.is_empty() {
        return Err(InputError::Empty);
    }
    std::str::from_utf8(token)
        .ok()
        .filter(|token| {
            let longest = N - 3;
            if longest == MAX_TOKEN {
                is_token_shaped(token)
            } else {
                token.len() <= longest && token.bytes().all(|byte| byte.is_ascii_graphic())
            }
        })
        .map(SecretString::from)
        .ok_or(InputError::Invalid)
}

struct Buffer<const N: usize>([u8; N]);

impl<const N: usize> Drop for Buffer<N> {
    fn drop(&mut self) {
        self.0.fill(0);
        // Que el compilador no descarte el borrado.
        std::hint::black_box(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::{InputError, Silenced, is_yes, read_token};
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};

    use pluton_application::SecretString;
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use rustix::termios::{LocalModes, tcgetattr};
    use secrecy::ExposeSecret;

    /// Un terminal falso: lo que se escribe en el primero es lo que «teclea» la persona.
    fn terminal() -> (File, File) {
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY;
        let master = openpt(flags).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let slave = OpenOptions::new()
            .read(true)
            .write(true)
            .open(name.to_str().unwrap())
            .unwrap();
        (File::from(master), slave)
    }

    fn pipe(text: &[u8]) -> Result<SecretString, InputError> {
        let (reader, writer) = rustix::pipe::pipe().unwrap();
        File::from(writer).write_all(text).unwrap();
        read_token(&reader, &mut Vec::new())
    }

    #[test]
    fn a_pipe_gives_the_whole_input_without_prompting() {
        let mut prompt = Vec::new();
        let (reader, writer) = rustix::pipe::pipe().unwrap();
        File::from(writer).write_all(b"example-token\n").unwrap();

        let token = read_token(&reader, &mut prompt).unwrap();

        assert_eq!(token.expose_secret(), "example-token");
        assert_eq!(prompt, [] as [u8; 0]);
    }

    #[test]
    fn rejects_what_cannot_be_a_token() {
        assert_eq!(pipe(b"").unwrap_err(), InputError::Empty);
        assert_eq!(pipe(b" \n").unwrap_err(), InputError::Empty);
        assert_eq!(pipe(b"one\ntwo\n").unwrap_err(), InputError::Invalid);
        assert_eq!(pipe(b"two words").unwrap_err(), InputError::Invalid);
        assert_eq!(pipe("tokén".as_bytes()).unwrap_err(), InputError::Invalid);
        assert_eq!(pipe(&[b'a'; 256]).unwrap_err(), InputError::Invalid);
        assert_eq!(pipe(&[b'a'; 4000]).unwrap_err(), InputError::Invalid);
        assert!(pipe(&[b'a'; 255]).is_ok());
    }

    #[test]
    fn a_terminal_does_not_echo_and_is_restored() {
        let (mut master, slave) = terminal();
        let before = tcgetattr(&slave).unwrap().local_modes;
        assert!(before.contains(LocalModes::ECHO));
        let typist = std::thread::spawn({
            let mut master = master.try_clone().unwrap();
            move || {
                // La petición sale cuando el eco ya está quitado.
                std::thread::sleep(std::time::Duration::from_millis(50));
                master.write_all(b"wrong\x15exampleX\x7f-token\r").unwrap();
            }
        });
        let silenced = Silenced::new(&slave).unwrap();
        assert!(
            !tcgetattr(&slave)
                .unwrap()
                .local_modes
                .contains(LocalModes::ECHO)
        );

        let token = read_token(&slave, &mut Vec::new()).unwrap();
        typist.join().unwrap();
        drop(silenced);

        assert_eq!(token.expose_secret(), "example-token");
        assert_eq!(tcgetattr(&slave).unwrap().local_modes, before);
        // Lo único que puede llegar al otro lado es la marca escrita ahora: nada de lo tecleado.
        (&slave).write_all(b"#").unwrap();
        let mut shown = [0; 64];
        let read = master.read(&mut shown).unwrap();
        assert_eq!(&shown[..read], b"#");
    }

    #[test]
    fn ctrl_c_cancels_without_leaving_the_terminal_silent() {
        let (mut master, slave) = terminal();
        let before = tcgetattr(&slave).unwrap().local_modes;
        let silenced = Silenced::new(&slave).unwrap();
        master.write_all(b"half\x03").unwrap();

        let token = read_token(&slave, &mut Vec::new());
        drop(silenced);

        assert_eq!(token.unwrap_err(), InputError::Cancelled);
        assert_eq!(tcgetattr(&slave).unwrap().local_modes, before);
    }

    #[test]
    fn only_an_explicit_yes_confirms() {
        assert!(is_yes("s\n") && is_yes("Sí\n") && is_yes("SI"));
        assert!(!is_yes("") && !is_yes("\n") && !is_yes("n") && !is_yes("yes please"));
    }
}
