import { expect, test } from "vitest";
import { quebrar } from "./desenho";

const ate = (letras: number) => (linha: string) => linha.length <= letras;

test("a linha enche até a palavra seguinte não caber", () => {
  expect(quebrar("O CORAÇÃO DISTANTE DE DEUS", ate(24))).toEqual(["O CORAÇÃO DISTANTE DE", "DEUS"]);
  expect(quebrar("SALMO 148", ate(24))).toEqual(["SALMO 148"]);
});

test("Enter muda de linha e sobra de espaço não conta", () => {
  expect(quebrar(" O coração \n\n distante  de Deus ", ate(24))).toEqual(["O coração", "distante de Deus"]);
  expect(quebrar("  ", ate(24))).toEqual([]);
});

test("palavra que não cabe fica sozinha na linha", () => {
  expect(quebrar("A PNEUMATOLOGIA BÍBLICA", ate(8))).toEqual(["A", "PNEUMATOLOGIA", "BÍBLICA"]);
});
