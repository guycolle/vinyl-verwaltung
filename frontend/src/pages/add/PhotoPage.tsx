import { useMutation } from "@tanstack/react-query";
import { Camera, ImageUp } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { Link, useNavigate } from "react-router";

import { request } from "../../api/client";
import type { RecognitionView } from "../../api/generated/RecognitionView";
import { errorMessage } from "../../api/messages";
import { searchParams } from "../../features/add/textSearch";
import { imageTypes, shrinkImage } from "../../lib/image";
import { Notice } from "../../ui/Notice";
import { PageHeader } from "../../ui/PageHeader";
import { Loading } from "../../ui/Status";

/** Larger photos cost more without better results. */
const photoEdge = 1024;

function useRecognize() {
  return useMutation({
    mutationFn: async (photo: File) => {
      const form = new FormData();
      form.append("photo", await shrinkImage(photo, photoEdge), "photo");
      return request<RecognitionView>("POST", "/api/recognize", { body: form });
    },
  });
}

/** Reads artist and title from a photo and passes them on to the search. */
export function PhotoPage() {
  const navigate = useNavigate();
  const recognize = useRecognize();
  const [preview, setPreview] = useState<string | null>(null);
  useEffect(() => {
    return () => {
      if (preview) {
        URL.revokeObjectURL(preview);
      }
    };
  }, [preview]);

  const start = (photo: File) => {
    setPreview(URL.createObjectURL(photo));
    recognize.mutate(photo, {
      onSuccess: (recognition) => {
        const params = searchParams({
          artist: recognition.artist ?? "",
          title: recognition.title ?? "",
          catalogNumber: recognition.catalog_number ?? "",
        });
        if (params.size > 0) {
          void navigate(`/hinzufuegen/suche?${params}`, { state: { recognition } });
        }
      },
    });
  };

  if (recognize.isPending) {
    return (
      <div className="stack narrow">
        <PageHeader title="Cover fotografieren" parent="/hinzufuegen" />
        {preview && <PhotoPreview url={preview} />}
        <Loading label="Das Cover wird gelesen …" />
      </div>
    );
  }
  return (
    <div className="stack narrow">
      <PageHeader title="Cover fotografieren" parent="/hinzufuegen" />
      {recognize.isError && <Notice tone="error">{errorMessage(recognize.error)}</Notice>}
      {/* A success with search terms leaves this page. */}
      {recognize.isSuccess && (
        <Notice tone="error">
          Auf dem Foto ist kein Album zu erkennen. Fotografiere das Cover gerade und ohne Spiegelung.
        </Notice>
      )}
      <p>
        Fotografiere die Vorderseite. Zeigt das Foto auch die Katalognummer auf Rücken oder Label, findet die App
        die genaue Pressung.
      </p>
      <div className="button-row">
        <PhotoButton label="Foto aufnehmen" Icon={Camera} fromCamera onPhoto={start} />
        <PhotoButton label="Bild wählen" Icon={ImageUp} onPhoto={start} />
      </div>
      {(recognize.isError || recognize.isSuccess) && (
        <p>
          Oder <Link to="/hinzufuegen/suche">suche nach dem Titel</Link>.
        </p>
      )}
    </div>
  );
}

function PhotoPreview({ url }: { url: string }) {
  const [isReadable, setIsReadable] = useState(true);
  if (!isReadable) {
    return null;
  }
  return (
    <img
      className="photo-preview"
      src={url}
      alt="Dein Foto"
      onError={() => {
        // HEIC in browsers that cannot show it.
        setIsReadable(false);
      }}
    />
  );
}

type PhotoButtonProps = {
  label: string;
  Icon: typeof Camera;
  /** Opens the camera of the phone directly. */
  fromCamera?: boolean;
  onPhoto: (photo: File) => void;
};

function PhotoButton({ label, Icon, fromCamera = false, onPhoto }: PhotoButtonProps) {
  const id = useId();
  return (
    <div className="file-button">
      <input
        id={id}
        type="file"
        className="visually-hidden"
        accept={imageTypes}
        {...(fromCamera && { capture: "environment" })}
        onChange={(event) => {
          const photo = event.target.files?.[0];
          if (photo) {
            onPhoto(photo);
          }
        }}
      />
      <label htmlFor={id} className={fromCamera ? "button button-primary" : "button"}>
        <Icon aria-hidden size={18} />
        {label}
      </label>
    </div>
  );
}
