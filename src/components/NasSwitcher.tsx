import { HardDrive, Server } from "lucide-react";
import type { NasVendor } from "../types";

interface Props {
  activeNas: NasVendor;
  onChange: (vendor: NasVendor) => void;
  disabled?: boolean;
}

export function NasSwitcher({ activeNas, onChange, disabled }: Props) {
  return (
    <div
      role="group"
      aria-label="选择当前操作的 NAS 设备"
      className="inline-flex items-center rounded-lg border border-slate-200 bg-slate-100/90 p-0.5 text-xs"
    >
      <button
        type="button"
        disabled={disabled}
        onClick={() => onChange("zspace")}
        className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 transition ${
          activeNas === "zspace"
            ? "bg-white font-medium text-blue-600 shadow-2xs"
            : "text-slate-500 hover:text-slate-700"
        }`}
      >
        <Server className="h-3 w-3" />
        极空间
      </button>
      <button
        type="button"
        disabled={disabled}
        onClick={() => onChange("fnos")}
        className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 transition ${
          activeNas === "fnos"
            ? "bg-white font-medium text-indigo-600 shadow-2xs"
            : "text-slate-500 hover:text-slate-700"
        }`}
      >
        <HardDrive className="h-3 w-3" />
        飞牛 fnOS
      </button>
    </div>
  );
}
