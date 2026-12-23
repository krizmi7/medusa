import { getDateLocale } from "@shared";
import { isPortuguese } from "@shared/l-core";
import { locale } from "@shared/l";
import { format, formatDistance, subMilliseconds } from "date-fns";
import type { FormatDistanceOptions } from "date-fns";

export type DateLike = number | Date | string;

export const formatDate = (date: DateLike): string => {
  if (Number.isNaN(new Date(date).getDate())) return "N/A";
  return format(date, isPortuguese(locale()) ? "dd/MM/yyyy" : "MM-dd-yyyy");
};

export function useDate() {
  return {
    formatDistance: (
      date: DateLike,
      baseDate: DateLike,
      options?: FormatDistanceOptions
    ) => {
      try {
        return formatDistance(date, baseDate, {
          ...options,
          locale: getDateLocale(locale()),
        });
      } catch (err) {
        console.error(err);
        return "";
      }
    },

    formatDiffInMillis: (
      millis: number,
      baseDate: DateLike,
      options?: FormatDistanceOptions
    ) => {
      try {
        return formatDistance(subMilliseconds(new Date(), millis), baseDate, {
          ...options,
          locale: getDateLocale(locale()),
        });
      } catch (err) {
        console.error(err);
        return "";
      }
    },

    formatDateTime: (date: DateLike): string => {
      try {
        return format(
          date,
          isPortuguese(locale()) ? "dd/MM/yyyy HH:mm" : "MM-dd-yyyy - hh:mm a",
          {
            locale: getDateLocale(locale()),
          }
        );
      } catch (err) {
        console.error(err);
        return "";
      }
    },

    formatDate,
  };
}
