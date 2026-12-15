/**
 * Pasta do Medusa no Google Drive (conta "pessoal" do Rclone).
 *
 * Até a 4.0.0 ela se chamava "HydraLivre". A partir da 4.0.1 é "Medusa Launcher"; a pasta antiga é
 * movida/juntada para a nova na primeira operação com o Drive de cada sessão (ver
 * ensureDriveFolder em libre-runtime.ts). Sem imports: pode ser usado em qualquer módulo.
 */
export const DRIVE_FOLDER_NAME = "Medusa Launcher";
export const LEGACY_DRIVE_FOLDER_NAME = "HydraLivre";
/** Raiz no Drive: perfil, biblioteca e fontes ficam aqui. */
export const DRIVE_ROOT = "pessoal:" + DRIVE_FOLDER_NAME;
/** Saves dos jogos (um subdiretório por jogo). */
export const DRIVE_SAVES = DRIVE_ROOT + "/Saves/v1/windows";
