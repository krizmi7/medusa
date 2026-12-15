import type { ReactNode, SVGProps } from "react";

/**
 * Ícones próprios da Medusa. Mesma grade (16×16) e proporções dos ícones herdados do Hydra
 * (Octicons), com desenhos novos: traço de 1,5 px, pontas e cantos arredondados, contorno.
 * Toques de identidade: olho com pupila de serpente, engrenagem hexagonal, troféu-cálice,
 * setas de baixar/enviar com bandeja curva, "apps" com um losango.
 * Mesmos nomes e propriedades dos Octicons (size, className, fill, verticalAlign, aria-label):
 * `components/icons` exporta estes no lugar dos originais; os não redesenhados continuam vindo
 * do pacote original.
 */
export interface MedusaIconProps extends Omit<SVGProps<SVGSVGElement>, "fill" | "ref"> {
  size?: number | "small" | "medium" | "large";
  fill?: string;
  verticalAlign?: "middle" | "text-bottom" | "text-top" | "top" | "unset";
}

const sizeOf = (size: MedusaIconProps["size"]) =>
  typeof size === "number" ? size : size === "medium" ? 32 : size === "large" ? 64 : 16;

function medusaIcon(name: string, glyph: ReactNode) {
  function Icon({ size = 16, className, fill, verticalAlign = "text-bottom", style, ...rest }: MedusaIconProps) {
    const px = sizeOf(size);
    const label = rest["aria-label"];
    return (
      <svg
        viewBox="0 0 16 16"
        width={px}
        height={px}
        className={className ? "octicon medusa-icon " + className : "octicon medusa-icon"}
        fill="none"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden={label ? undefined : true}
        role={label ? "img" : undefined}
        focusable="false"
        style={{ display: "inline-block", overflow: "visible", verticalAlign, ...(fill ? { color: fill } : null), ...style }}
        {...rest}
      >
        {glyph}
      </svg>
    );
  }
  Icon.displayName = name;
  return Icon;
}

export const GearIcon = medusaIcon(
  "GearIcon",
  <>
    <path d="M8 1.6l5.5 3.2v6.4L8 14.4l-5.5-3.2V4.8z"/>
    <circle cx="8" cy="8" r="2.2"/>
  </>
);

export const FileDirectoryIcon = medusaIcon(
  "FileDirectoryIcon",
  <>
    <path d="M1.8 4.2c0-.8.6-1.4 1.4-1.4h3l1.4 1.7h5.2c.8 0 1.4.6 1.4 1.4v6.1c0 .8-.6 1.4-1.4 1.4H3.2c-.8 0-1.4-.6-1.4-1.4z"/>
    <path d="M1.8 7h12.4"/>
  </>
);

export const DownloadIcon = medusaIcon(
  "DownloadIcon",
  <>
    <path d="M8 1.8v7.6"/>
    <path d="M4.9 6.6L8 9.6l3.1-3"/>
    <path d="M2 10.6c0 2 1.6 3.6 3.6 3.6h4.8c2 0 3.6-1.6 3.6-3.6"/>
  </>
);

export const UploadIcon = medusaIcon(
  "UploadIcon",
  <>
    <path d="M8 9.8V2.2"/>
    <path d="M4.9 5L8 2l3.1 3"/>
    <path d="M2 10.6c0 2 1.6 3.6 3.6 3.6h4.8c2 0 3.6-1.6 3.6-3.6"/>
  </>
);

export const TrophyIcon = medusaIcon(
  "TrophyIcon",
  <>
    <path d="M4.6 2h6.8v3.6c0 1.9-1.5 3.4-3.4 3.4S4.6 7.5 4.6 5.6z"/>
    <path d="M4.6 3.4H3.2C2.4 3.4 1.8 4 1.8 4.8c0 1.3 1 2.3 2.4 2.4"/>
    <path d="M11.4 3.4h1.4c.8 0 1.4.6 1.4 1.4 0 1.3-1 2.3-2.4 2.4"/>
    <path d="M8 9v2.6"/>
    <path d="M5.2 14h5.6M6 11.6h4"/>
  </>
);

export const PlayIcon = medusaIcon(
  "PlayIcon",
  <>
    <path d="M4.8 2.9c0-.8.9-1.3 1.6-.9l6.4 4.1c.6.4.6 1.4 0 1.8l-6.4 4.1c-.7.4-1.6-.1-1.6-.9z"/>
  </>
);

export const SearchIcon = medusaIcon(
  "SearchIcon",
  <>
    <circle cx="7" cy="7" r="4.6"/>
    <path d="M10.4 10.4l3.8 3.8"/>
    <path d="M5 5.6c.4-.8 1.1-1.3 2-1.4"/>
  </>
);

export const TrashIcon = medusaIcon(
  "TrashIcon",
  <>
    <path d="M2.4 4.2h11.2"/>
    <path d="M6 4.2V2.8c0-.5.4-.9.9-.9h2.2c.5 0 .9.4.9.9v1.4"/>
    <path d="M3.8 4.2l.7 8.6c.1.8.7 1.4 1.5 1.4h4c.8 0 1.4-.6 1.5-1.4l.7-8.6"/>
    <path d="M6.6 7v4.4M9.4 7v4.4"/>
  </>
);

export const PencilIcon = medusaIcon(
  "PencilIcon",
  <>
    <path d="M10.6 2.3a1.6 1.6 0 012.3 0l.8.8a1.6 1.6 0 010 2.3l-7.9 7.9-3.5.8.8-3.5z"/>
    <path d="M9.4 3.5l3.1 3.1"/>
  </>
);

export const XIcon = medusaIcon(
  "XIcon",
  <>
    <path d="M3.6 3.6l8.8 8.8M12.4 3.6l-8.8 8.8"/>
  </>
);

export const CheckIcon = medusaIcon(
  "CheckIcon",
  <>
    <path d="M2.6 8.6l3.4 3.2 7.4-7.6"/>
  </>
);

export const PlusIcon = medusaIcon(
  "PlusIcon",
  <>
    <path d="M8 2.6v10.8M2.6 8h10.8"/>
  </>
);

export const PlusCircleIcon = medusaIcon(
  "PlusCircleIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
    <path d="M8 5v6M5 8h6"/>
  </>
);

export const XCircleIcon = medusaIcon(
  "XCircleIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
    <path d="M5.8 5.8l4.4 4.4M10.2 5.8l-4.4 4.4"/>
  </>
);

export const CheckCircleIcon = medusaIcon(
  "CheckCircleIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
    <path d="M5.2 8.2l1.9 1.8 3.7-3.8"/>
  </>
);

export const CheckCircleFillIcon = medusaIcon(
  "CheckCircleFillIcon",
  <>
    <path fill="currentColor" stroke="none" fillRule="evenodd" d="M8 1a7 7 0 110 14A7 7 0 018 1zm3.3 5.3a.75.75 0 00-1.1-1l-3.1 3.2-1.4-1.3a.75.75 0 10-1 1.1l2 1.9c.3.3.8.3 1.1 0z"/>
  </>
);

export const XCircleFillIcon = medusaIcon(
  "XCircleFillIcon",
  <>
    <path fill="currentColor" stroke="none" fillRule="evenodd" d="M8 1a7 7 0 110 14A7 7 0 018 1zM6.3 5.2a.75.75 0 00-1.1 1.1L6.9 8 5.2 9.7a.75.75 0 101.1 1.1L8 9.1l1.7 1.7a.75.75 0 101.1-1.1L9.1 8l1.7-1.7a.75.75 0 10-1.1-1.1L8 6.9z"/>
  </>
);

export const SyncIcon = medusaIcon(
  "SyncIcon",
  <>
    <path d="M13.2 6.4A5.4 5.4 0 003.4 4.6"/>
    <path d="M3 2.2v2.8h2.8"/>
    <path d="M2.8 9.6a5.4 5.4 0 009.8 1.8"/>
    <path d="M13 13.8V11h-2.8"/>
  </>
);

export const LinkExternalIcon = medusaIcon(
  "LinkExternalIcon",
  <>
    <path d="M7 2.8H4.2c-.8 0-1.4.6-1.4 1.4v7.6c0 .8.6 1.4 1.4 1.4h7.6c.8 0 1.4-.6 1.4-1.4V9"/>
    <path d="M9.4 2.4h4.2v4.2M13.4 2.6L7.6 8.4"/>
  </>
);

export const LinkIcon = medusaIcon(
  "LinkIcon",
  <>
    <path d="M6.6 9.4a2.6 2.6 0 003.7 0l2.4-2.4a2.6 2.6 0 00-3.7-3.7l-.7.7"/>
    <path d="M9.4 6.6a2.6 2.6 0 00-3.7 0L3.3 9a2.6 2.6 0 003.7 3.7l.7-.7"/>
  </>
);

export const ClockIcon = medusaIcon(
  "ClockIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
    <path d="M8 4.6V8l2.4 1.6"/>
  </>
);

export const HistoryIcon = medusaIcon(
  "HistoryIcon",
  <>
    <path d="M2.4 8a5.6 5.6 0 101.7-4"/>
    <path d="M2.2 2.4v2.8h2.8"/>
    <path d="M8 5v3.2l2 1.3"/>
  </>
);

export const CalendarIcon = medusaIcon(
  "CalendarIcon",
  <>
    <rect x="2" y="3.2" width="12" height="10.8" rx="1.6"/>
    <path d="M2 6.6h12M5.2 1.8v2.6M10.8 1.8v2.6"/>
    <path fill="currentColor" stroke="none" d="M4.6 9h1.6v1.6H4.6zM7.2 9h1.6v1.6H7.2z"/>
  </>
);

export const ChevronDownIcon = medusaIcon(
  "ChevronDownIcon",
  <>
    <path d="M4 6l4 4 4-4"/>
  </>
);

export const ChevronUpIcon = medusaIcon(
  "ChevronUpIcon",
  <>
    <path d="M4 10l4-4 4 4"/>
  </>
);

export const ChevronLeftIcon = medusaIcon(
  "ChevronLeftIcon",
  <>
    <path d="M10 4L6 8l4 4"/>
  </>
);

export const ChevronRightIcon = medusaIcon(
  "ChevronRightIcon",
  <>
    <path d="M6 4l4 4-4 4"/>
  </>
);

export const ArrowLeftIcon = medusaIcon(
  "ArrowLeftIcon",
  <>
    <path d="M13.4 8H2.8M6.6 4.2L2.8 8l3.8 3.8"/>
  </>
);

export const ArrowRightIcon = medusaIcon(
  "ArrowRightIcon",
  <>
    <path d="M2.6 8h10.6M9.4 4.2L13.2 8l-3.8 3.8"/>
  </>
);

export const ArrowDownIcon = medusaIcon(
  "ArrowDownIcon",
  <>
    <path d="M8 2.6v10.6M4.2 9.4L8 13.2l3.8-3.8"/>
  </>
);

export const ArrowUpIcon = medusaIcon(
  "ArrowUpIcon",
  <>
    <path d="M8 13.4V2.8M4.2 6.6L8 2.8l3.8 3.8"/>
  </>
);

export const EyeIcon = medusaIcon(
  "EyeIcon",
  <>
    <path d="M1.4 8c1.6-2.9 3.9-4.4 6.6-4.4s5 1.5 6.6 4.4c-1.6 2.9-3.9 4.4-6.6 4.4S3 10.9 1.4 8z"/>
    <path fill="currentColor" stroke="none" d="M8 5.2c.7.8.9 1.9.9 2.8s-.2 2-.9 2.8c-.7-.8-.9-1.9-.9-2.8s.2-2 .9-2.8z"/>
  </>
);

export const EyeClosedIcon = medusaIcon(
  "EyeClosedIcon",
  <>
    <path d="M1.6 6.2c1.6 2.4 3.8 3.6 6.4 3.6s4.8-1.2 6.4-3.6"/>
    <path d="M4 8.9l-1 1.6M8 9.8v1.9M12 8.9l1 1.6"/>
  </>
);

export const HeartIcon = medusaIcon(
  "HeartIcon",
  <>
    <path d="M8 13.6S1.8 10 1.8 5.8A3.2 3.2 0 018 4.4a3.2 3.2 0 016.2 1.4C14.2 10 8 13.6 8 13.6z"/>
  </>
);

export const HeartFillIcon = medusaIcon(
  "HeartFillIcon",
  <>
    <path fill="currentColor" stroke="none" d="M8 14.4s-6.9-3.9-6.9-8.6A3.9 3.9 0 018 3.5a3.9 3.9 0 016.9 2.3c0 4.7-6.9 8.6-6.9 8.6z"/>
  </>
);

export const StarIcon = medusaIcon(
  "StarIcon",
  <>
    <path d="M8 1.9l1.8 3.8 4.1.5-3 2.9.8 4.1L8 11.2l-3.7 2 .8-4.1-3-2.9 4.1-.5z"/>
  </>
);

export const StarFillIcon = medusaIcon(
  "StarFillIcon",
  <>
    <path fill="currentColor" stroke="none" d="M8 1.2l2.2 4.4 4.8.6-3.5 3.4.9 4.8L8 12.1l-4.4 2.3.9-4.8L1 6.2l4.8-.6z"/>
  </>
);

export const PersonIcon = medusaIcon(
  "PersonIcon",
  <>
    <circle cx="8" cy="5.2" r="2.8"/>
    <path d="M2.6 14c.5-2.7 2.7-4.4 5.4-4.4s4.9 1.7 5.4 4.4"/>
  </>
);

export const ImageIcon = medusaIcon(
  "ImageIcon",
  <>
    <rect x="1.8" y="2.6" width="12.4" height="10.8" rx="1.8"/>
    <path d="M2 11.2l3.4-3.4 2.6 2.6 1.8-1.8 4.2 4"/>
    <circle cx="10.6" cy="5.8" r="1.2"/>
  </>
);

export const FileIcon = medusaIcon(
  "FileIcon",
  <>
    <path d="M3.2 2.8c0-.6.5-1 1-1h5l3.6 3.6v7.8c0 .6-.5 1-1 1H4.2c-.5 0-1-.4-1-1z"/>
    <path d="M9 1.8v3.8h3.8"/>
  </>
);

export const AlertIcon = medusaIcon(
  "AlertIcon",
  <>
    <path d="M7.1 2.4a1 1 0 011.8 0l5.4 9.8a1 1 0 01-.9 1.5H2.6a1 1 0 01-.9-1.5z"/>
    <path d="M8 6v3.2"/>
    <path fill="currentColor" stroke="none" d="M8 10.6a.9.9 0 110 1.8.9.9 0 010-1.8z"/>
  </>
);

export const AlertFillIcon = medusaIcon(
  "AlertFillIcon",
  <>
    <path fill="currentColor" stroke="none" fillRule="evenodd" d="M6.5 1.9a1.7 1.7 0 013 0l5.5 10a1.7 1.7 0 01-1.5 2.5h-11A1.7 1.7 0 011 11.9zM8 5.2a.8.8 0 00-.8.8v3.2a.8.8 0 001.6 0V6a.8.8 0 00-.8-.8zm0 5.2a.9.9 0 100 1.8.9.9 0 000-1.8z"/>
  </>
);

export const InfoIcon = medusaIcon(
  "InfoIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
    <path d="M8 7.2v4"/>
    <path fill="currentColor" stroke="none" d="M8 4.2a.9.9 0 110 1.8.9.9 0 010-1.8z"/>
  </>
);

export const QuestionIcon = medusaIcon(
  "QuestionIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
    <path d="M6.2 6.2a1.9 1.9 0 113 1.5c-.7.5-1.2.9-1.2 1.7"/>
    <path fill="currentColor" stroke="none" d="M8 10.8a.85.85 0 110 1.7.85.85 0 010-1.7z"/>
  </>
);

export const AppsIcon = medusaIcon(
  "AppsIcon",
  <>
    <rect x="2" y="2" width="5" height="5" rx="1.4"/>
    <rect x="9" y="9" width="5" height="5" rx="1.4"/>
    <rect x="2" y="9" width="5" height="5" rx="1.4"/>
    <path d="M11.5 1.6l2.9 2.9-2.9 2.9-2.9-2.9z"/>
  </>
);

export const BookIcon = medusaIcon(
  "BookIcon",
  <>
    <path d="M8 4.2C6.6 3 4.6 2.6 2 2.8v9.6c2.6-.2 4.6.2 6 1.4 1.4-1.2 3.4-1.6 6-1.4V2.8c-2.6-.2-4.6.2-6 1.4z"/>
    <path d="M8 4.2v9.6"/>
  </>
);

export const ArchiveIcon = medusaIcon(
  "ArchiveIcon",
  <>
    <rect x="1.6" y="2.4" width="12.8" height="3.6" rx="1"/>
    <path d="M2.8 6v6.2c0 .8.6 1.4 1.4 1.4h7.6c.8 0 1.4-.6 1.4-1.4V6"/>
    <path d="M6.4 8.8h3.2"/>
  </>
);

export const StackIcon = medusaIcon(
  "StackIcon",
  <>
    <path d="M8 1.8l6 3.2-6 3.2-6-3.2z"/>
    <path d="M2 8l6 3.2L14 8"/>
    <path d="M2 11l6 3.2 6-3.2"/>
  </>
);

export const ToolsIcon = medusaIcon(
  "ToolsIcon",
  <>
    <path d="M10.2 2a3.4 3.4 0 00-3.4 4.6L2.4 11a1.5 1.5 0 002.1 2.1L9 8.7A3.4 3.4 0 0013.8 5L12 6.8l-2-.6-.6-2L11.2 2.4c-.3-.3-.6-.4-1-.4z"/>
  </>
);

export const OrganizationIcon = medusaIcon(
  "OrganizationIcon",
  <>
    <path d="M2.4 14V3.4c0-.8.6-1.4 1.4-1.4h4c.8 0 1.4.6 1.4 1.4V14"/>
    <path d="M9.2 6.6h3c.8 0 1.4.6 1.4 1.4v6"/>
    <path d="M1.6 14h12.8M5 5h1.6M5 7.8h1.6M5 10.6h1.6"/>
  </>
);

export const ThumbsupIcon = medusaIcon(
  "ThumbsupIcon",
  <>
    <path d="M4.6 7.2l2.6-5c.9 0 1.6.8 1.5 1.7l-.3 2.3h3.8c.9 0 1.5.8 1.3 1.7l-1 4.6c-.2.7-.8 1.3-1.6 1.3H4.6z"/>
    <path d="M1.8 7.2h2.8v6.6H1.8z"/>
  </>
);

export const HomeIcon = medusaIcon(
  "HomeIcon",
  <>
    <path d="M2 7.4L8 2.4l6 5"/>
    <path d="M3.6 6.2v6.4c0 .8.6 1.4 1.4 1.4h1.8v-3.6h2.4V14H11c.8 0 1.4-.6 1.4-1.4V6.2"/>
  </>
);

export const VideoIcon = medusaIcon(
  "VideoIcon",
  <>
    <rect x="1.6" y="2.6" width="12.8" height="8.8" rx="1.6"/>
    <path d="M5.6 14h4.8"/>
    <path d="M6.8 5.2v3.6L9.8 7z"/>
  </>
);

export const ZapIcon = medusaIcon(
  "ZapIcon",
  <>
    <path d="M9 1.6L3.4 9h4.2L7 14.4 12.6 7H8.4z"/>
  </>
);

export const BellIcon = medusaIcon(
  "BellIcon",
  <>
    <path d="M3.6 11.4V7.2a4.4 4.4 0 018.8 0v4.2l1.2 1.2H2.4z"/>
    <path d="M6.4 14a1.7 1.7 0 003.2 0"/>
  </>
);

export const GlobeIcon = medusaIcon(
  "GlobeIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
    <path d="M1.8 8h12.4"/>
    <path d="M8 1.8c1.8 1.8 2.6 3.9 2.6 6.2S9.8 12.4 8 14.2C6.2 12.4 5.4 10.3 5.4 8S6.2 3.6 8 1.8z"/>
  </>
);

export const CloudIcon = medusaIcon(
  "CloudIcon",
  <>
    <path d="M4.6 12.8a3 3 0 01-.4-6 4 4 0 017.7-.8 3.4 3.4 0 01-.3 6.8z"/>
  </>
);

export const CloudOfflineIcon = medusaIcon(
  "CloudOfflineIcon",
  <>
    <path d="M5.4 12.8h-.8a3 3 0 01-.4-6M6 3.6a4 4 0 015.9 2.6 3.4 3.4 0 011.3 5.8"/>
    <path d="M2.2 2.2l11.6 11.6"/>
  </>
);

export const ShieldCheckIcon = medusaIcon(
  "ShieldCheckIcon",
  <>
    <path d="M8 1.8l5 1.8v4c0 3.2-2.1 5.6-5 6.6-2.9-1-5-3.4-5-6.6v-4z"/>
    <path d="M5.6 8l1.7 1.6 3.1-3.2"/>
  </>
);

export const FilterIcon = medusaIcon(
  "FilterIcon",
  <>
    <path d="M2 3h12l-4.6 5.4v4.2L6.6 14V8.4z"/>
  </>
);

export const FlameIcon = medusaIcon(
  "FlameIcon",
  <>
    <path d="M8 14.2c-2.7 0-4.6-1.9-4.6-4.4 0-2.9 2.4-4 2.6-7.4 2.2 1.2 3 2.8 3 4.2.7-.4 1.2-1.1 1.4-2 1.6 1.4 2.2 3.2 2.2 5.2 0 2.5-1.9 4.4-4.6 4.4z"/>
  </>
);

export const GraphIcon = medusaIcon(
  "GraphIcon",
  <>
    <path d="M2 2v12h12"/>
    <path d="M4.6 10.4l2.6-3 2.4 1.8 3.8-4.8"/>
  </>
);

export const ChecklistIcon = medusaIcon(
  "ChecklistIcon",
  <>
    <path d="M2 3.8l1.2 1.2 2-2.2M2 9.2l1.2 1.2 2-2.2"/>
    <path d="M7.4 4h6.6M7.4 9.4h6.6M7.4 13h4"/>
  </>
);

export const KeyIcon = medusaIcon(
  "KeyIcon",
  <>
    <circle cx="5.4" cy="10.6" r="3.2"/>
    <path d="M7.7 8.3L13.6 2.4M11.2 4.8l1.8 1.8M9.6 6.4l1.4 1.4"/>
  </>
);

export const LockIcon = medusaIcon(
  "LockIcon",
  <>
    <rect x="2.6" y="7" width="10.8" height="7" rx="1.6"/>
    <path d="M5 7V5a3 3 0 016 0v2"/>
    <path d="M8 9.8v1.6"/>
  </>
);

export const UnlockIcon = medusaIcon(
  "UnlockIcon",
  <>
    <rect x="2.6" y="7" width="10.8" height="7" rx="1.6"/>
    <path d="M5 7V5a3 3 0 015.8-1.1"/>
    <path d="M8 9.8v1.6"/>
  </>
);

export const CircleIcon = medusaIcon(
  "CircleIcon",
  <>
    <circle cx="8" cy="8" r="6.2"/>
  </>
);
