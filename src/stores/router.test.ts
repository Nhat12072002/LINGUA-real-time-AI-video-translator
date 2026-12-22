import { fireEvent } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { goBack, goForward, listenForBackAndForward, navigate, type Route, resetRouter, routerStore } from "./router";

const current = (): Route | undefined => routerStore.getState().entries[routerStore.getState().index];

beforeEach(() => resetRouter({ page: "dashboard" }));

it("goes back and forward through the pages", () => {
  navigate({ page: "history" });
  navigate({ page: "history", sessionId: "s1" });
  goBack();
  expect(current()).toEqual({ page: "history" });
  goBack();
  goBack();
  expect(current()).toEqual({ page: "dashboard" });
  goForward();
  goForward();
  goForward();
  expect(current()).toEqual({ page: "history", sessionId: "s1" });
});

it("forgets the way forward after a new page", () => {
  navigate({ page: "live" });
  goBack();
  navigate({ page: "voices" });
  goForward();
  expect(current()).toEqual({ page: "voices" });
});

it("adds no entry for the page that is already open", () => {
  navigate({ page: "settings", section: "audio" });
  navigate({ page: "settings", section: "audio" });
  goBack();
  expect(current()).toEqual({ page: "dashboard" });
});

it("replaces the current entry when asked", () => {
  navigate({ page: "settings", section: "audio" });
  navigate({ page: "settings", section: "privacy" }, { replace: true });
  goBack();
  expect(current()).toEqual({ page: "dashboard" });
});

it("listens to the mouse buttons and to Alt with the arrow keys", () => {
  const stop = listenForBackAndForward();
  navigate({ page: "live" });
  fireEvent.mouseUp(window, { button: 3 });
  expect(current()).toEqual({ page: "dashboard" });
  fireEvent.mouseUp(window, { button: 4 });
  expect(current()).toEqual({ page: "live" });
  fireEvent.keyDown(window, { key: "ArrowLeft" });
  expect(current()).toEqual({ page: "live" });
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(current()).toEqual({ page: "dashboard" });
  fireEvent.keyDown(window, { key: "ArrowRight", altKey: true });
  expect(current()).toEqual({ page: "live" });
  stop();
  fireEvent.mouseUp(window, { button: 3 });
  expect(current()).toEqual({ page: "live" });
});
