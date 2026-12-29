//! Saída de som, aberta só quando precisa. Sem ela, o trailer segue mudo.

/// Quanto som já fica com o sistema antes de sair na caixa.
pub const ADIANTADO: f64 = 0.12;

pub use sistema::Saida;

#[cfg(windows)]
mod sistema {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::time::Duration;

    use windows_sys::Win32::Media::Audio::*;

    /// As funções de som de sempre do Windows: tocam na saída padrão e misturam com os outros programas.
    pub struct Saida {
        aparelho: HWAVEOUT,
        por_segundo: f64,
        fila: RefCell<VecDeque<Box<Pedaco>>>,
    }

    /// O Windows lê o pedaço enquanto ele toca: precisa ficar no mesmo lugar da memória.
    struct Pedaco {
        cabeca: WAVEHDR,
        som: Vec<f32>,
    }

    const TAMANHO: u32 = std::mem::size_of::<WAVEHDR>() as u32;
    const PRONTO: u32 = 1;

    impl Saida {
        pub fn nova(taxa: u32, canais: u8) -> Option<Saida> {
            let formato = WAVEFORMATEX {
                // Números de 32 bits com vírgula.
                wFormatTag: 3,
                nChannels: canais as u16,
                nSamplesPerSec: taxa,
                nAvgBytesPerSec: taxa * canais as u32 * 4,
                nBlockAlign: canais as u16 * 4,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            let mut aparelho = std::ptr::null_mut();
            let erro = unsafe { waveOutOpen(&mut aparelho, WAVE_MAPPER, &formato, 0, 0, CALLBACK_NULL) };
            (erro == 0).then(|| Saida { aparelho, por_segundo: taxa as f64 * canais as f64, fila: RefCell::default() })
        }

        /// Solta o que já tocou e diz quanto ainda falta, em segundos.
        fn falta(&self) -> f64 {
            let mut fila = self.fila.borrow_mut();
            while let Some(p) = fila.front_mut() {
                if unsafe { std::ptr::read_volatile(&raw const p.cabeca.dwFlags) } & PRONTO == 0 {
                    break;
                }
                unsafe { waveOutUnprepareHeader(self.aparelho, &mut p.cabeca, TAMANHO) };
                fila.pop_front();
            }
            fila.iter().map(|p| p.som.len()).sum::<usize>() as f64 / self.por_segundo
        }

        /// Entrega o som, esperando enquanto já houver bastante na fila.
        pub fn tocar(&self, som: &[f32]) -> bool {
            for parte in som.chunks((self.por_segundo * 0.02) as usize & !7) {
                let mut espera = 0;
                while self.falta() > super::ADIANTADO {
                    std::thread::sleep(Duration::from_millis(4));
                    espera += 1;
                    // O aparelho sumiu (um fone desligado, por exemplo).
                    if espera > 500 {
                        return false;
                    }
                }
                let mut p = Box::new(Pedaco { cabeca: unsafe { std::mem::zeroed() }, som: parte.to_vec() });
                p.cabeca.lpData = p.som.as_mut_ptr().cast();
                p.cabeca.dwBufferLength = std::mem::size_of_val(p.som.as_slice()) as u32;
                unsafe {
                    if waveOutPrepareHeader(self.aparelho, &mut p.cabeca, TAMANHO) != 0 {
                        return false;
                    }
                    if waveOutWrite(self.aparelho, &mut p.cabeca, TAMANHO) != 0 {
                        waveOutUnprepareHeader(self.aparelho, &mut p.cabeca, TAMANHO);
                        return false;
                    }
                }
                self.fila.borrow_mut().push_back(p);
            }
            true
        }

        pub fn calar(&self) {
            unsafe { waveOutReset(self.aparelho) };
            self.falta();
        }
    }

    impl Drop for Saida {
        fn drop(&mut self) {
            self.calar();
            let sobrou = !self.fila.borrow().is_empty();
            unsafe { waveOutClose(self.aparelho) };
            if sobrou {
                // O Windows não devolveu: melhor perder um pouco de memória do que soltar o que ele ainda lê.
                std::mem::forget(self.fila.take());
            }
        }
    }
}

#[cfg(not(windows))]
mod sistema {
    /// Pelo PulseAudio ou pelo PipeWire.
    pub struct Saida {
        ponteiro: *mut libc::c_void,
        escrever: unsafe extern "C" fn(*mut libc::c_void, *const libc::c_void, usize, *mut libc::c_int) -> libc::c_int,
        limpar: unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_int) -> libc::c_int,
        fechar: unsafe extern "C" fn(*mut libc::c_void),
    }

    #[repr(C)]
    struct Formato {
        tipo: libc::c_int,
        taxa: u32,
        canais: u8,
    }
    #[repr(C)]
    struct Folga {
        maximo: u32,
        alvo: u32,
        antes: u32,
        minimo: u32,
        pedaco: u32,
    }
    type Abrir = unsafe extern "C" fn(
        *const libc::c_char, *const libc::c_char, libc::c_int, *const libc::c_char, *const libc::c_char,
        *const Formato, *const libc::c_void, *const Folga, *mut libc::c_int,
    ) -> *mut libc::c_void;

    impl Saida {
        pub fn nova(taxa: u32, canais: u8) -> Option<Saida> {
            unsafe {
                let biblioteca = libc::dlopen(c"libpulse-simple.so.0".as_ptr(), libc::RTLD_NOW);
                if biblioteca.is_null() {
                    return None;
                }
                let funcao = |nome: &std::ffi::CStr| Some(libc::dlsym(biblioteca, nome.as_ptr())).filter(|p| !p.is_null());
                let abrir: Abrir = std::mem::transmute(funcao(c"pa_simple_new")?);
                let escrever = std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(*mut libc::c_void, *const libc::c_void, usize, *mut libc::c_int) -> libc::c_int>(funcao(c"pa_simple_write")?);
                let limpar = std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_int) -> libc::c_int>(funcao(c"pa_simple_flush")?);
                let fechar = std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(*mut libc::c_void)>(funcao(c"pa_simple_free")?);
                // 5: números de 32 bits com vírgula. 1: tocar.
                let formato = Formato { tipo: 5, taxa, canais };
                let folga = Folga { maximo: u32::MAX, alvo: (taxa as f64 * super::ADIANTADO) as u32 * canais as u32 * 4, antes: u32::MAX, minimo: u32::MAX, pedaco: u32::MAX };
                let ponteiro = abrir(std::ptr::null(), c"Medusa".as_ptr(), 1, std::ptr::null(), c"Trailer".as_ptr(), &formato, std::ptr::null(), &folga, std::ptr::null_mut());
                (!ponteiro.is_null()).then(|| Saida { ponteiro, escrever, limpar, fechar })
            }
        }
        pub fn tocar(&self, som: &[f32]) -> bool {
            unsafe { (self.escrever)(self.ponteiro, som.as_ptr().cast(), std::mem::size_of_val(som), std::ptr::null_mut()) >= 0 }
        }
        pub fn calar(&self) {
            unsafe {
                (self.limpar)(self.ponteiro, std::ptr::null_mut());
            }
        }
    }

    impl Drop for Saida {
        fn drop(&mut self) {
            unsafe { (self.fechar)(self.ponteiro) }
        }
    }
}
