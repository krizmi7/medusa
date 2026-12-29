# leveldb-sys 2.0.9, com dois consertos para o Windows

Igual ao publicado em crates.io (licença em `LICENSE`; o LevelDB é BSD, com a licença em `deps/leveldb-1.22/LICENSE`), menos
`src/build.rs`, que no Windows põe a biblioteca do C++ dentro do programa, e `deps/leveldb-1.22/util/env_windows.cc`:

- os caminhos, que chegam em UTF-8, vão para o Windows pelas funções "W". As funções "A" usam a página de códigos do sistema, e
  o banco de quem tem acento no nome do usuário não abria;
- a primeira abertura usa `InitOnceExecuteOnce` em vez de `std::call_once`, que quebra em programas montados com o MinGW.

No Linux nada muda.
