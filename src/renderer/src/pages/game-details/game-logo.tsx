import { useEffect, useState } from "react";
import type { Game, ShopDetailsWithAssets } from "@types";

interface GameLogoProps {
  game: Game | null;
  shopDetails: ShopDetailsWithAssets | null;
}

const getImageWithCustomPriority = (
  customUrl: string | null | undefined,
  originalUrl: string | null | undefined,
  fallbackUrl?: string | null | undefined
) => {
  return customUrl || originalUrl || fallbackUrl || "";
};

export function GameLogo({ game, shopDetails }: Readonly<GameLogoProps>) {
  const isCustomGame = game?.shop === "custom";
  // Medusa: se a imagem do logo nao existir, mostra o titulo em texto.
  const [logoFailed, setLogoFailed] = useState(false);

  // Jogo personalizado: logo escolhido pelo usuário; senão, o do jogo da Steam ligado a ele.
  const logoImage = isCustomGame
    ? game?.logoImageUrl || shopDetails?.assets?.logoImageUrl || ""
    : getImageWithCustomPriority(
        game?.customLogoImageUrl,
        shopDetails?.assets?.logoImageUrl
      );

  useEffect(() => setLogoFailed(false), [logoImage]);

  if (logoFailed) {
    return <div className="game-details__game-logo-text">{game?.title ?? shopDetails?.name}</div>;
  }

  if (isCustomGame) {
    // For custom games, show logo image if available, otherwise show game title as text
    if (logoImage) {
      return (
        <img
          src={logoImage}
          className="game-details__game-logo"
          alt={game?.title}
          onError={() => setLogoFailed(true)}
        />
      );
    } else {
      return <div className="game-details__game-logo-text">{game?.title}</div>;
    }
  } else {
    // For non-custom games, show logo image if available. A Medusa: sem logo (pacote da Steam,
    // jogo fora da Steam), o nome do jogo em texto — o fundo pode ser de um jogo incluído no pacote.
    return logoImage ? (
      <img
        src={logoImage}
        className="game-details__game-logo"
        alt={game?.title}
        onError={() => setLogoFailed(true)}
      />
    ) : (
      <div className="game-details__game-logo-text">
        {game?.title ?? shopDetails?.assets?.title ?? shopDetails?.name}
      </div>
    );
  }
}
