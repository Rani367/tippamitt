import { MITT } from "./mitt-picture.ts";

export const Mitt = ({ className = "" }: { className?: string }) => <img className={`mitt ${className}`.trim()} src={MITT} alt="" draggable={false} />;
