import { registerEvent } from "../register-event";
import { isOnline } from "@main/services/connectivity";

/** Estado da conexão para a interface (modo local quando false). */
const getConnectivity = async () => isOnline();

registerEvent("getConnectivity", getConnectivity);
