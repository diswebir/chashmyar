import { Camera } from "lucide-react";
import { useAppStore } from "../store/useAppStore";
import { IS_TAURI } from "../lib/bridge";
import { t } from "../lib/i18n";
import { Toggle } from "./ui";

/** Manual session-only override; the status is not proof of capture pixels. */
export default function CaptureMode() {
  const eye = useAppStore((s) => s.snapshot.eye);
  const setMode = useAppStore((s) => s.setCaptureMode);
  const requested = eye.captureMode ?? false;
  const state = eye.captureState ?? "off";
  const message = state === "error"
    ? "توقف افکت تمام‌صفحه تأیید نشد؛ فعلاً عکس نگیرید یا ضبط را شروع نکنید."
    : state === "pending"
      ? "در حال توقف افکت‌ها؛ پیش از عکس یا ضبط منتظر بمانید."
      : state === "released"
        ? "افکت تمام‌صفحه و لایه تیرگی چشم‌یار متوقف شدند. یک عکس یا ویدئوی کوتاه آزمایشی را بررسی کنید؛ نتیجه تضمین نمی‌شود."
        : "خاموش است؛ افکت تمام‌صفحه ممکن است در عکس یا ویدئو ثبت شود.";
  return (
    <section className="space-y-2 rounded-2xl border border-sky-400/20 bg-sky-400/[0.04] p-3" data-testid="capture-mode">
      <div className="flex items-center gap-2 text-sky-200"><Camera size={14} aria-hidden="true" /><span className="text-[11px] font-semibold">{t("عکس و ضبط صفحه")}</span></div>
      <Toggle
        checked={requested}
        onChange={(enabled) => void setMode(enabled)}
        label={t("حالت ثبت تصویر (موقت)")}
        description={t("برای Print Screen یا OBS دستی روشن کنید؛ پس از پایان خاموش کنید.")}
      />
      <p className="text-[11px] leading-6 text-slate-400">
        {t("تا زمان خاموش‌کردن، برنامه توقف پوشش منوها، تیرگی نرم‌افزاری و کمک دید رنگی چشم‌یار را درخواست می‌کند؛ گرما همچنان از Gamma درخواست می‌شود. تنظیمات ذخیره‌شده تغییر نمی‌کنند.")}
        {" "}{t("این حالت ضبط را خودکار تشخیص نمی‌دهد و با راه‌اندازی دوباره برنامه خاموش می‌شود.")}
      </p>
      <p role="status" aria-live="polite" data-testid="capture-mode-status" data-status={state}
        className={state === "error" || state === "pending" ? "text-[11px] leading-6 text-amber-300" : "text-[11px] leading-6 text-slate-300"}>
        {t(message)}
      </p>
      <p className="text-[11px] leading-6 text-slate-500">{t("فیلترهای دیگر، Gamma، HDR و روش ضبط ممکن است خروجی را تغییر دهند. در صورت باقی‌ماندن ته‌رنگ، محافظ چشم را موقتاً خاموش و دوباره آزمایش کنید.")}</p>
      {!IS_TAURI ? <p className="text-[11px] leading-5 text-slate-500">{t("پیش‌نمایش مرورگر فقط وضعیت را شبیه‌سازی می‌کند و عکسی از نمایشگر نمی‌گیرد.")}</p> : null}
    </section>
  );
}
