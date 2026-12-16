// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { getStyleSchema } from "@/lib/style-schema";
import { TemplateSettings } from "./template-settings";

afterEach(cleanup);

it.each(["相机机身合成", "相机机身合成-横版"])("lets %s choose a body without losing photo fit", (name) => {
  const onChange = vi.fn();
  const onReset = vi.fn();
  render(<TemplateSettings schema={getStyleSchema(name)!} value={{ visual: { photo_fit: "contain" } }}
    onChange={onChange} onReset={onReset} />);
  const select = screen.getByRole("combobox", { name: "相机机身" }) as HTMLSelectElement;
  expect(select.value).toBe("auto");
  expect(screen.getByRole("option", { name: "完整显示" })).toBeTruthy();
  fireEvent.change(select, { target: { value: "FUJIFILM X-T3" } });
  expect(onChange).toHaveBeenCalledWith({ visual: { camera_model: "FUJIFILM X-T3", photo_fit: "contain" } });
  fireEvent.click(screen.getByRole("button", { name: "恢复模板默认值" }));
  expect(onReset).toHaveBeenCalledOnce();
});
