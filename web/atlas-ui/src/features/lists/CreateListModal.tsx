import { useRouter } from "@tanstack/react-router";
import { literalInputProps } from "../../shared/ui/forms/literalInputProps";
import { SavedTagField } from "../saved-tags/SavedTagField";
import { useSavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { isUnconfirmedMutation } from "../../api/apiError";
import { CheckListDirectory } from "./CheckListDirectory";
import { listNameConflictHelp } from "./listNameConflict";
import { AtlasModal as Modal } from "../../shared/ui/overlays/AtlasModal";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Form, Input } from "antd";
import { useRef, useState } from "react";
import { invalidateSavedListQueries } from "./savedListQueries";
import { createSavedList } from "../../api/atlasApi";
import type { CreateSavedListRequest } from "../../generated/atlas";
import { normalizeTags } from "../../shared/savedTags";

type CreateListFormValues = {
  name: string;
  tags?: string[];
};

export function CreateListModal({
  onCancel,
  onCreated,
  open,
}: {
  onCancel: () => void;
  onCreated: (slug: string) => void;
  open: boolean;
}) {
  const paused = useSavedWritesPaused();
  const [form] = Form.useForm<CreateListFormValues>();
  const queryClient = useQueryClient();
  const inFlight = useRef(false);
  const [directoryChecked, setDirectoryChecked] = useState(false);
  const create = useMutation({
    mutationFn: (request: CreateSavedListRequest) => createSavedList(request),
    onSuccess: async (view) => {
      await invalidateSavedListQueries(queryClient, [
        view.list.list_key,
        view.list.slug,
      ]);
      onCreated(view.list.slug);
      form.resetFields();
    },
    onSettled: () => {
      inFlight.current = false;
    },
  });

  const uncertain = create.isError && isUnconfirmedMutation(create.error);
  const atlasRouter = useRouter();
  const nameConflict = listNameConflictHelp(create.error, atlasRouter);
  const blocked = paused || (uncertain && !directoryChecked);
  function close() {
    if (inFlight.current) return;
    form.resetFields();
    if (!uncertain) create.reset();
    onCancel();
  }
  return (
    <Modal
      transitionName=""
      confirmLoading={create.isPending}
      cancelButtonProps={{ disabled: create.isPending }}
      closable={{ disabled: create.isPending }}
      keyboard={!create.isPending}
      mask={{ closable: !create.isPending }}
      okText={uncertain ? "Create another list" : "Create list"}
      onCancel={close}
      confirmDiscard={{
        when: () =>
          Boolean(
            form.getFieldValue("name")?.trim() ||
            normalizeTags(form.getFieldValue("tags")).length,
          ),
        onDiscard: close,
      }}
      okButtonProps={{ disabled: blocked }}
      onOk={() => {
        if (!blocked) form.submit();
      }}
      open={open}
      title="New list"
    >
      <Form
        form={form}
        layout="vertical"
        disabled={paused || create.isPending}
        onFinish={(values) => {
          if (inFlight.current || blocked) return;
          setDirectoryChecked(false);
          inFlight.current = true;
          create.mutate({
            name: values.name,
            tags: normalizeTags(values.tags),
          });
        }}
      >
        <Form.Item
          label="Name"
          name="name"
          help={nameConflict}
          validateStatus={nameConflict ? "error" : undefined}
          validateFirst
          rules={[{ required: true, whitespace: true, message: "Name is required." }]}
        >
          <Input
            {...literalInputProps}
            aria-invalid={nameConflict ? true : undefined}
            onChange={() => {
              if (nameConflict) create.reset();
            }}
          />
        </Form.Item>
        <SavedTagField open={open} />
      </Form>
      {create.error && !nameConflict && (
        <ErrorNotice
          error={create.error}
          outcome={uncertain ? "uncertain" : undefined}
          title={
            uncertain
              ? "List creation could not be confirmed"
              : "List could not be created"
          }
          description={
            uncertain
              ? "Check the list directory before creating another list."
              : undefined
          }
          action={
            uncertain && (
              <CheckListDirectory onChecked={() => setDirectoryChecked(true)} />
            )
          }
        />
      )}
    </Modal>
  );
}
